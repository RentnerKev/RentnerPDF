//! Logical inline content and its prepared styles. Each paragraph keeps one
//! text flow while retaining the source order needed for tagged PDF.

use std::{str::Chars, sync::Arc};

use super::paint_style::fill;
use super::text::{
    DecorationLine, PreparedParagraph, TextLeaf, decoration_lines, starts_word, transform,
};
use crate::display::{Fill, LinkTarget};
use crate::error::{Error, ErrorCode};
use crate::ir::InlineRun;
use crate::navigation::{self, ElementData, link_target};
use crate::style::{Gradient, StyledInline, TextStyle, TextTransform};
use crate::text::{
    FontRegistry, Run, RunBoundary, ShapedParagraph, ShapedText, StyledTextRun, TextWrapMode,
    Typesetter,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum InlineTagKind {
    Text,
    Span,
    Strong,
    Em,
    Code,
    Link,
}

impl InlineTagKind {
    pub(super) fn from_role(role: Option<&str>) -> Self {
        match role {
            Some("strong") => Self::Strong,
            Some("em") => Self::Em,
            Some("code") => Self::Code,
            _ => Self::Span,
        }
    }
}

pub(super) struct InlineTagNode {
    pub(super) parent: Option<u32>,
    pub(super) kind: InlineTagKind,
    pub(super) lang: Option<Arc<str>>,
    pub(super) link: Option<InlineLink>,
    /// The span's `data-*` attributes.
    pub(super) element: Option<Arc<ElementData>>,
}

pub(super) struct InlineLink {
    pub(super) target: LinkTarget,
    pub(super) label: String,
}

/// Bound the description repeated in each annotation of a wrapped link.
const MAX_LINK_LABEL_CHARS: usize = 1024;

impl InlineTagNode {
    /// The tag of `span`. `text` gives what it reads as, for the label of a
    /// link.
    pub(super) fn span(
        span: &InlineRun,
        text: impl FnOnce() -> String,
        parent: Option<u32>,
    ) -> Self {
        let link = span.href.as_deref().and_then(|href| {
            let target = link_target(href)?;
            let text = text();
            let label = text.trim();
            let label = if label.is_empty() { href } else { label };
            let mut chars = label
                .split_whitespace()
                .enumerate()
                .flat_map(|(index, word)| {
                    (index > 0).then_some(' ').into_iter().chain(word.chars())
                });
            let mut label: String = chars.by_ref().take(MAX_LINK_LABEL_CHARS).collect();
            if chars.next().is_some() {
                label.push('…');
            }
            Some(InlineLink { target, label })
        });
        let kind = if link.is_some() {
            InlineTagKind::Link
        } else {
            InlineTagKind::from_role(span.role.as_deref())
        };
        Self {
            parent,
            kind,
            lang: span.lang.as_deref().map(Arc::from),
            link,
            element: navigation::element(None, span.dataset.as_ref()),
        }
    }
}

pub(super) struct InlinePaint {
    /// The enclosing span's style; `None` for the paragraph's own. A parent
    /// comes before its children in [`InlineContent::styles`].
    pub(super) parent: Option<usize>,
    /// The number of spans around this style; 0 for the paragraph's own.
    pub(super) depth: u32,
    pub(super) paragraph: Arc<PreparedParagraph>,
    pub(super) fill: Fill,
    /// The backgrounds of this span and the spans around it, outermost
    /// first.
    pub(super) backgrounds: Arc<[InlineBackground]>,
    pub(super) decorations: Option<Box<[DecorationLine]>>,
    /// The span's opacity with everything in it; 1 for the paragraph's own
    /// style, whose box has the opacity.
    pub(super) opacity: f32,
    /// The innermost of this span and the spans around it with an opacity
    /// below 1, as an index into [`InlineContent::styles`]; 0 without one.
    pub(super) group: usize,
    pub(super) visible: bool,
}

/// A span's background and the band it fills on each line: the span's line
/// height around its primary font's ascent and descent, in points. Nested
/// spans in other sizes paint it with the same band.
#[derive(Clone)]
pub(super) struct InlineBackground {
    pub(super) fill: Option<Fill>,
    /// Painted over `fill`, once along all lines of the span.
    pub(super) gradient: Option<Arc<Gradient>>,
    /// The span's style, an index into [`InlineContent::styles`].
    pub(super) owner: usize,
    pub(super) line_height: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
}

impl InlinePaint {
    pub(super) fn span(
        fonts: &FontRegistry,
        style: &TextStyle,
        paragraph: Arc<PreparedParagraph>,
        styles: &[Self],
        parent_index: usize,
        &StyledInline {
            background,
            opacity,
            visible,
            ..
        }: &StyledInline,
        gradient: Option<Arc<Gradient>>,
    ) -> Self {
        let parent = &styles[parent_index];
        let group = if opacity < 1.0 {
            // This span's style comes next.
            styles.len()
        } else {
            parent.group
        };
        let backgrounds = if background.is_none() && gradient.is_none() {
            Arc::clone(&parent.backgrounds)
        } else {
            let size = paragraph.style.font_size;
            let face = paragraph
                .chain
                .primary()
                .and_then(|primary| fonts.face(primary.id));
            let (ascent, descent) = face.map_or((0.8, 0.2), |face| (face.ascent, face.descent));
            let own = InlineBackground {
                fill: background.map(fill),
                gradient,
                // This span's style comes next.
                owner: styles.len(),
                line_height: paragraph.style.line_height.resolve(size),
                ascent: ascent * size,
                descent: descent * size,
            };
            parent.backgrounds.iter().cloned().chain([own]).collect()
        };
        let decorations = decoration_lines(
            &style.decorations,
            &paragraph.style,
            fonts,
            &paragraph.chain,
        );
        Self {
            parent: Some(parent_index),
            depth: parent.depth + 1,
            paragraph,
            fill: fill(style.color),
            backgrounds,
            decorations,
            opacity,
            group,
            visible,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct InlinePart {
    pub(super) tag: u32,
    pub(super) style: usize,
    pub(super) link: Option<u32>,
    /// The innermost enclosing span with `data-*` attributes.
    pub(super) element: Option<u32>,
}

/// A note between the parts of a text.
pub(super) struct InlineNote {
    /// Its index in the notes of the document.
    pub(super) index: u32,
    /// The part after it.
    pub(super) part: usize,
    /// The style of the text around it.
    pub(super) style: usize,
    /// The span around it.
    pub(super) tag: Option<u32>,
}

pub(super) struct InlineContent {
    pub(super) tags: Vec<InlineTagNode>,
    pub(super) styles: Vec<InlinePaint>,
    pub(super) parts: Vec<InlinePart>,
    pub(super) notes: Vec<InlineNote>,
    /// The paragraph's ellipsis, if its lines can end with one.
    ellipsis: Option<InlinePart>,
}

impl InlineContent {
    /// The content of `root`; `visible` says whether its box is.
    pub(super) fn new(root: &TextLeaf, visible: bool) -> Self {
        Self {
            tags: Vec::new(),
            styles: vec![InlinePaint {
                parent: None,
                depth: 0,
                paragraph: Arc::clone(&root.paragraph),
                fill: root.fill,
                decorations: root.decorations.clone(),
                backgrounds: Arc::from([]),
                opacity: 1.0,
                group: 0,
                visible,
            }],
            parts: Vec::new(),
            notes: Vec::new(),
            ellipsis: None,
        }
    }

    /// Whether any text can be visible.
    pub(super) fn is_shown(&self) -> bool {
        self.styles.iter().any(|style| style.visible)
    }

    /// The visible part of `text`, whose part `i` ends at byte `ends[i]`.
    pub(super) fn visible_source(&self, text: &str, ends: &[usize]) -> String {
        let mut start = 0;
        let mut visible = String::with_capacity(text.len());
        for (part, &end) in self.parts.iter().zip(ends) {
            if self.styles[part.style].visible {
                visible.push_str(text.get(start..end).unwrap_or_default());
            }
            start = end;
        }
        visible
    }

    /// The visible text of `paragraph`, which this content was shaped to.
    pub(super) fn visible_text(&self, paragraph: &ShapedParagraph) -> String {
        let mut visible = String::with_capacity(paragraph.text.len());
        for run in paragraph.runs.iter() {
            let part = run.inline().and_then(|index| self.part(index));
            if part.is_some_and(|part| self.styles[part.style].visible) {
                for cluster in paragraph.clusters.get(run.clusters.clone()).unwrap_or(&[]) {
                    visible.push_str(paragraph.text.get(cluster.text()).unwrap_or_default());
                }
            }
        }
        visible
    }

    /// The part of a run with inline index `index`.
    pub(super) fn part(&self, index: u32) -> Option<InlinePart> {
        if index == Run::ELLIPSIS {
            return self.ellipsis;
        }
        self.parts.get(index as usize).copied()
    }

    /// The group directly inside group `outer` that holds `style`, a style
    /// of that group; `None` if it belongs to `outer` itself.
    pub(super) fn inner_group(&self, style: usize, outer: usize) -> Option<usize> {
        let mut inner = None;
        let mut group = self.styles[style].group;
        while group != outer {
            inner = Some(group);
            // Only the paragraph's own style, in group 0, has no parent.
            group = self.styles[self.styles[group].parent?].group;
        }
        inner
    }

    /// Adds the ellipsis after all parts. It has the paragraph's own style
    /// and belongs to no span or link, as in CSS.
    pub(super) fn add_ellipsis(&mut self) -> Result<(), Error> {
        self.ellipsis = Some(InlinePart {
            tag: self.text_tag(None)?,
            style: 0,
            link: None,
            element: None,
        });
        Ok(())
    }

    pub(super) fn add_tag(&mut self, node: InlineTagNode) -> Result<u32, Error> {
        let index = inline_index(self.tags.len())?;
        self.tags.push(node);
        Ok(index)
    }

    pub(super) fn add_text(
        &mut self,
        parent: Option<u32>,
        style: usize,
        link: Option<u32>,
        element: Option<u32>,
    ) -> Result<(), Error> {
        let tag = self.text_tag(parent)?;
        self.parts.push(InlinePart {
            tag,
            style,
            link,
            element,
        });
        Ok(())
    }

    /// The text node for more text in `parent`: the last one if it is there.
    fn text_tag(&mut self, parent: Option<u32>) -> Result<u32, Error> {
        if self
            .tags
            .last()
            .is_some_and(|tag| tag.kind == InlineTagKind::Text && tag.parent == parent)
        {
            return inline_index(self.tags.len() - 1);
        }
        self.add_tag(InlineTagNode {
            parent,
            kind: InlineTagKind::Text,
            lang: None,
            link: None,
            element: None,
        })
    }

    /// The style of the innermost span that encloses both styles.
    fn common_style(&self, mut first: usize, mut second: usize) -> usize {
        while first != second {
            // A parent comes before its children, so the later style is
            // never the root.
            let later = if first > second {
                &mut first
            } else {
                &mut second
            };
            *later = self.styles[*later].parent.unwrap_or(0);
        }
        first
    }

    /// Shapes `source`, whose part `i` ends at byte `ends[i]`, with the
    /// styles of its parts.
    pub(super) fn shape(
        &self,
        typesetter: &mut Typesetter<'_>,
        root: &PreparedParagraph,
        source: &str,
        ends: Option<&[usize]>,
    ) -> Result<ShapedText, Error> {
        let ends = ends
            .filter(|ends| ends.len() == self.parts.len())
            .ok_or_else(|| {
                Error::new(ErrorCode::Internal, "inline text offsets are out of step")
            })?;
        let mut text = String::with_capacity(source.len());
        let mut runs: Vec<StyledTextRun<'_>> = Vec::new();
        let lowered = self
            .styles
            .iter()
            .any(|style| style.paragraph.transform == TextTransform::Lowercase)
            .then(|| source.to_lowercase());
        let mut casing = InlineCasing {
            lowered: lowered.as_deref().map(str::chars),
            capitalize: self
                .styles
                .iter()
                .any(|style| style.paragraph.transform == TextTransform::Capitalize),
            word_start: true,
        };
        let mut start = 0;
        let mut notes = NotePlaces::new(&self.notes);
        for (index, (&end, part)) in ends.iter().zip(&self.parts).enumerate() {
            notes.before_part(index, &text);
            let literal = source.get(start..end).ok_or_else(|| {
                Error::new(ErrorCode::Internal, "inline text offsets are out of step")
            })?;
            start = end;
            if literal.is_empty() {
                continue;
            }
            let paragraph = &self.styles[part.style].paragraph;
            let before = text.len();
            casing.append(literal, paragraph.transform, &mut text);
            if paragraph.style.font_size == 0.0 {
                text.truncate(before);
                continue;
            }
            if let Some(last) = runs.last_mut()
                && self.parts[last.index as usize] == *part
            {
                last.end = text.len();
            } else {
                // The paragraph's first run has no predecessor.
                let start = RunBoundary {
                    wraps: true,
                    depth: 0,
                };
                let boundary = runs.last().map_or(start, |last| {
                    let previous = self.parts[last.index as usize].style;
                    let common = &self.styles[self.common_style(previous, part.style)];
                    RunBoundary {
                        wraps: common.paragraph.style.text_wrap_mode == TextWrapMode::Wrap,
                        depth: common.depth,
                    }
                });
                runs.push(StyledTextRun {
                    end: text.len(),
                    index: inline_index(index)?,
                    style: &paragraph.style,
                    chain: &paragraph.chain,
                    boundary,
                });
            }
        }
        if runs.is_empty() {
            return Ok(ShapedText::default());
        }
        let mut shaped = typesetter.shape_inline(&text, &root.style, &root.chain, &runs)?;
        if !self.notes.is_empty() {
            notes.before_part(usize::MAX, &text);
            shaped.notes = Some(notes.in_text(&shaped.paragraph.text));
        }
        Ok(shaped)
    }
}

/// Finds the places of notes in a shaped text. White space collapses before a
/// text is shaped, so the places are counted in the other characters.
struct NotePlaces<'a> {
    notes: std::iter::Peekable<std::slice::Iter<'a, InlineNote>>,
    /// How many characters are before each note.
    places: Vec<usize>,
    /// The characters before this byte are counted.
    end: usize,
    count: usize,
}

impl<'a> NotePlaces<'a> {
    fn new(notes: &'a [InlineNote]) -> Self {
        Self {
            notes: notes.iter().peekable(),
            places: Vec::new(),
            end: 0,
            count: 0,
        }
    }

    /// Places the notes before part `index`, which comes after `text`.
    #[inline]
    fn before_part(&mut self, index: usize, text: &str) {
        while self.notes.next_if(|note| note.part <= index).is_some() {
            let new = text.get(self.end..).unwrap_or_default();
            self.count += new.chars().filter(|c| !c.is_whitespace()).count();
            self.end = text.len();
            self.places.push(self.count);
        }
    }

    /// The byte offsets in `text` after the characters before each note.
    fn in_text(self, text: &str) -> Box<[usize]> {
        let mut characters = text.char_indices().filter(|(_, c)| !c.is_whitespace());
        let (mut count, mut end) = (0, 0);
        let offset = |place: usize| {
            if let Some(last) = place.checked_sub(count + 1) {
                end = characters
                    .nth(last)
                    .map_or(text.len(), |(start, c)| start + c.len_utf8());
                count = place;
            }
            end
        };
        self.places.into_iter().map(offset).collect()
    }
}

/// Case conversion keeps the word context across styles and field segments.
struct InlineCasing<'a> {
    lowered: Option<Chars<'a>>,
    capitalize: bool,
    word_start: bool,
}

impl InlineCasing<'_> {
    fn append(&mut self, source: &str, mode: TextTransform, text: &mut String) {
        if self.lowered.is_none() && !self.capitalize {
            let transformed = transform(source, mode);
            text.push_str(transformed.as_deref().unwrap_or(source));
            return;
        }
        for character in source.chars() {
            let first = starts_word(&mut self.word_start, character);
            if let Some(lowered) = &mut self.lowered {
                // The final form of Greek sigma changes with context, but
                // occupies the same number of scalars as the isolated mapping.
                let mapped = lowered.take(character.to_lowercase().count());
                if mode == TextTransform::Lowercase {
                    text.extend(mapped);
                    continue;
                }
                mapped.for_each(drop);
            }
            if mode == TextTransform::Uppercase || (mode == TextTransform::Capitalize && first) {
                text.extend(character.to_uppercase());
            } else {
                text.push(character);
            }
        }
    }
}

fn inline_index(index: usize) -> Result<u32, Error> {
    u32::try_from(index)
        .map_err(|_| Error::new(ErrorCode::LimitExceeded, "too many inline text parts"))
}
