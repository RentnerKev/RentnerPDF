//! The boxes of spans: padding, borders, margins, rounded corners and
//! shadows around a part of a text. As in CSS, what is at the left and at the
//! right moves the text, and what is above and below does not change the
//! height of the line.

use std::ops::Range;
use std::sync::Arc;

use super::InlineContent;
use crate::layout::box_style::{NodeRole, StyleInput, convert};
use crate::layout::geometry::Rect;
use crate::layout::paint_style::Decoration;
use crate::style::{ComputedStyle, Direction, Gradient, Rgba};
use crate::text::{Inset, RunBoundary, ShapedText, SpanEdge, StyledTextRun, TextWrapMode};

/// The most space in points at one side of a span: the largest side of a
/// page.
const MAX_SPACE: f32 = 14_400.0;

/// The box of a span. Percentages count as zero: they would need the width of
/// the lines, for which the text is shaped once.
pub(in crate::layout) struct InlineBox {
    /// Only the left and the right one have an effect.
    margin: Rect<f32>,
    pub(in crate::layout) border: Rect<f32>,
    pub(in crate::layout) padding: Rect<f32>,
    pub(in crate::layout) decoration: Decoration,
}

impl InlineBox {
    /// The box that `style` asks for; `None` for a span that has at most a
    /// background.
    pub(super) fn new(
        style: &ComputedStyle,
        color: Rgba,
        font_size: f32,
        gradient: Option<&Arc<Gradient>>,
    ) -> Option<Arc<Self>> {
        let margin = &style.margin;
        let has_none = margin.left.is_none()
            && margin.right.is_none()
            && style.padding.is_empty()
            && style.border_width.is_empty()
            && style.border_radius.is_empty()
            && style.shadow.is_none();
        if has_none {
            return None;
        }
        let converted = convert(&StyleInput {
            style,
            font_size,
            role: NodeRole::Container,
            // The sides are those of the page already.
            direction: Direction::Ltr,
            may_have_columns: false,
        });
        let within = |space: f32| space.clamp(-MAX_SPACE, MAX_SPACE);
        let frame = Self {
            margin: Rect {
                top: 0.0,
                bottom: 0.0,
                ..converted.margin.resolve(None).map(within)
            },
            border: converted.border.non_negative(None).map(within),
            padding: converted.padding.non_negative(None).map(within),
            decoration: Decoration::new(style, color, font_size, &converted, gradient.cloned()),
        };
        let is_plain = [frame.margin, frame.border, frame.padding] == [Rect::all(0.0); 3]
            && !frame.decoration.has_radius
            && frame.decoration.shadows.is_empty();
        (!is_plain).then(|| Arc::new(frame))
    }

    /// The space outside of the border at the left or at the right end.
    pub(in crate::layout) fn outside(&self, is_right: bool) -> f32 {
        if is_right {
            self.margin.right
        } else {
            self.margin.left
        }
    }

    /// All the space between the text and what is beside the span.
    pub(in crate::layout) fn space(&self, is_right: bool) -> f32 {
        let inside = if is_right {
            self.border.right + self.padding.right
        } else {
            self.border.left + self.padding.left
        };
        self.outside(is_right) + inside
    }
}

impl InlineContent {
    /// Whether a span has a box.
    pub(super) fn has_boxes(&self) -> bool {
        self.styles.iter().any(|style| style.frame.is_some())
    }

    /// The runs inside of each span with a box, with the style of the span.
    /// `styles` are those of the runs, in logical order.
    fn boxed_runs(&self, styles: impl Iterator<Item = usize>) -> Vec<(usize, Range<usize>)> {
        let mut found: Vec<Option<Range<usize>>> = vec![None; self.styles.len()];
        for (index, style) in styles.enumerate() {
            let mut span = self.styles[style].boxed;
            while span != 0 {
                found[span].get_or_insert(index..index).end = index + 1;
                let parent = self.styles[span].parent.unwrap_or(0);
                span = self.styles[parent].boxed;
            }
        }
        let is_found = |(span, runs): (usize, Option<_>)| runs.map(|runs| (span, runs));
        found.into_iter().enumerate().filter_map(is_found).collect()
    }

    /// Separates the white space at both ends of each span with a box from
    /// the text in it: it stays outside of the box, wherever a line ends.
    pub(super) fn split_spaces<'a>(
        &self,
        text: &str,
        runs: Vec<StyledTextRun<'a>>,
    ) -> Vec<StyledTextRun<'a>> {
        let style = |run: &StyledTextRun<'_>| self.parts[run.index as usize].style;
        let mut cuts = Vec::new();
        for (_, range) in self.boxed_runs(runs.iter().map(style)) {
            let start = range.start.checked_sub(1).map_or(0, |last| runs[last].end);
            let end = runs[range.end - 1].end;
            let inside = text.get(start..end).unwrap_or_default().trim_start();
            let from = end - inside.len();
            cuts.extend([from, from + inside.trim_end().len()]);
        }
        cuts.sort_unstable();
        let mut cuts = cuts.into_iter().peekable();
        let mut output = Vec::with_capacity(runs.len() + cuts.len());
        let mut start = 0;
        for run in runs {
            let mut boundary = run.boundary;
            while let Some(cut) = cuts.next_if(|&cut| cut < run.end) {
                if cut > start {
                    let end = cut;
                    output.push(StyledTextRun {
                        end,
                        boundary,
                        ..run
                    });
                    let style = &self.styles[style(&run)];
                    boundary = RunBoundary {
                        wraps: style.paragraph.style.text_wrap_mode == TextWrapMode::Wrap,
                        depth: style.depth,
                    };
                    start = cut;
                }
            }
            output.push(StyledTextRun { boundary, ..run });
            start = run.end;
        }
        output
    }

    /// Finds the ends of the spans with a box in `shaped` and makes space for
    /// them.
    pub(super) fn add_boxes(&self, shaped: &mut ShapedText) {
        let style = |index| self.part(index).map_or(0, |part| part.style);
        let styles = shaped.paragraph.runs.iter();
        let styles = styles.map(|run| run.inline().map_or(0, style));
        let mut edges = Vec::new();
        for (span, runs) in self.boxed_runs(styles) {
            let Some(ends) = shaped.paragraph.visual_ends(runs) else {
                continue;
            };
            for (offset, is_right) in ends.into_iter().zip([false, true]) {
                edges.push(SpanEdge {
                    offset,
                    is_right,
                    span,
                });
            }
        }
        edges.sort_by_key(|edge| edge.offset);
        for edge in &edges {
            let space = self.styles[edge.span]
                .frame
                .as_ref()
                .map_or(0.0, |frame| frame.space(edge.is_right));
            let (left, right) = if edge.is_right {
                (0.0, space)
            } else {
                (space, 0.0)
            };
            if space != 0.0 {
                shaped.add_inset(Inset {
                    offset: edge.offset,
                    left,
                    right,
                });
            }
        }
        shaped.edges = Some(edges.into());
    }
}
