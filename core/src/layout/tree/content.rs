//! The texts of the tree: markers, placeholders, inline parts and the shaping
//! of all paragraphs.

use std::sync::Arc;

use super::node::BoxId;
use super::sharing::{SHAPE_SHARE_MAX_BYTES, SHAPE_SHARE_MIN_JOBS, ShapeReuse, ShapeShareCache};
use super::{Builder, InlineParent, PendingPath, PendingText};
use crate::error::{Error, ErrorCode};
use crate::ir::{MarkerSet, Placeholder, TextContent, TextPart};
use crate::layout::fields::{Segment, estimate};
use crate::layout::inline::{InlineContent, InlineNote, InlinePaint, InlineTagKind, InlineTagNode};
use crate::layout::shaping::{ShapeJob, shape_all};
use crate::layout::text::{PreparedParagraph, Shaped, TextLeaf, prepare_paragraph};
use crate::parallel::Parallel;
use crate::style::{StyledInline, TextStyleId};

impl Builder<'_> {
    /// The index of marker `name`.
    fn marker_name(&mut self, name: &str) -> usize {
        if let Some(&index) = self.names.get(name) {
            return index;
        }
        let index = self.tree.marker_names.len();
        self.tree.marker_names.push(name.to_owned());
        self.tree.marker_first_values.push(None);
        self.names.insert(name.to_owned(), index);
        index
    }

    /// Records the markers a content node sets; a marker without a value
    /// takes the node's text.
    pub(super) fn markers(&mut self, id: BoxId, markers: &[MarkerSet], text: Option<&TextContent>) {
        if markers.is_empty() {
            return;
        }
        let mut set = Vec::with_capacity(markers.len());
        let mut literal = None;
        for marker in markers {
            let Some(value) = marker.value.as_deref().map(Arc::<str>::from).or_else(|| {
                text.map(|text| {
                    Arc::clone(literal.get_or_insert_with(|| Arc::from(text.literal())))
                })
            }) else {
                continue;
            };
            let name = self.marker_name(&marker.name);
            if let Some(first) = self.tree.marker_first_values.get_mut(name)
                && first.is_none()
            {
                *first = Some(value.clone());
            }
            set.push((name, value));
        }
        self.tree.node_mut(id).extras_mut().markers = Some(set.into_boxed_slice());
        self.mark_dynamic(id);
    }

    /// Marks `id` and its ancestors for the walk after pagination.
    pub(super) fn mark_dynamic(&mut self, id: BoxId) {
        self.tree.has_dynamic_content = true;
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.tree.node_mut(id);
            if node.dynamic {
                break;
            }
            node.dynamic = true;
            current = node.parent;
        }
    }

    /// Marks `id`, which has an aspect ratio, and the boxes around it whose
    /// width can depend on that.
    pub(super) fn mark_ratio(&mut self, id: BoxId) {
        let mut current = Some(id);
        while let Some(id) = current {
            let node = self.tree.node_mut(id);
            if node.holds_ratio || node.is_hidden() {
                break;
            }
            node.holds_ratio = true;
            current = node.parent.filter(|_| !node.is_out_of_flow());
        }
    }

    /// The segments of a text with placeholders, or `None` for plain text.
    pub(super) fn segments(&mut self, text: &TextContent) -> Option<Box<[Segment]>> {
        let TextContent::Parts(parts) = text else {
            return None;
        };
        if !text.has_fields() {
            return None;
        }
        let mut segments = Vec::with_capacity(parts.len());
        for part in parts {
            segments.push(match part {
                TextPart::Text(literal) => Segment::Text(literal.clone()),
                TextPart::Field(field) => self.field_segment(field),
                // Texts with these have inline content.
                TextPart::Span(_) | TextPart::Note(_) => return None,
            });
        }
        Some(segments.into_boxed_slice())
    }

    fn field_segment(&mut self, field: &Placeholder) -> Segment {
        match field {
            Placeholder::PageNumber(field) => Segment::PageNumber(field.format),
            Placeholder::PageReference(field) => {
                Segment::PageReference(field.target.clone(), field.format, None)
            }
            Placeholder::TotalPages(field) => Segment::TotalPages(
                field.scope.unwrap_or_default(),
                field.format.unwrap_or_default(),
            ),
            Placeholder::Marker(field) => Segment::Marker(
                self.marker_name(&field.name),
                field.select.unwrap_or_default(),
            ),
        }
    }

    pub(super) fn inline_parts(
        &mut self,
        content: &TextContent,
        output: &mut InlineContent,
        styles: &mut std::slice::Iter<'_, StyledInline>,
        segments: &mut Vec<Segment>,
        parent: InlineParent<'_>,
    ) -> Result<(), Error> {
        let TextContent::Parts(parts) = content else {
            output.add_text(parent.tag, parent.paint, parent.link, parent.element)?;
            segments.push(Segment::Text(content.literal()));
            return Ok(());
        };
        for (index, part) in parts.iter().enumerate() {
            let segment = match part {
                TextPart::Text(text) => Segment::Text(text.clone()),
                TextPart::Note(note) => {
                    output.notes.push(InlineNote {
                        index: self.tree.notes.add(note)?,
                        part: segments.len(),
                        style: parent.paint,
                        tag: parent.tag,
                    });
                    continue;
                }
                TextPart::Field(Placeholder::PageReference(field)) => Segment::PageReference(
                    field.target.clone(),
                    field.format,
                    Some(format!("{}[{index}]", parent.path)),
                ),
                TextPart::Field(field) => self.field_segment(field),
                TextPart::Span(span) => {
                    let style = styles.next().ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "inline styles are out of step")
                    })?;
                    let text = || {
                        let inner = styles.clone().map(|style| style.visible);
                        span.text.visible_literal(style.visible, inner)
                    };
                    let paint = output.styles.len();
                    let node = InlineTagNode::span(span, paint, text, parent.tag);
                    let is_link = node.kind == InlineTagKind::Link;
                    let has_element = node.element.is_some();
                    let tag = output.add_tag(node)?;
                    let role = InlineTagKind::from_role(span.role.as_deref());
                    let child_tag = if is_link && role != InlineTagKind::Span {
                        output.add_tag(InlineTagNode {
                            parent: Some(tag),
                            style: paint,
                            kind: role,
                            lang: None,
                            link: None,
                            element: None,
                        })?
                    } else {
                        tag
                    };
                    let lang = span.lang.as_deref().or(parent.lang);
                    let paragraph = self.prepared_paragraph(style.text, lang);
                    let text = self.pools.text(style.text);
                    let font_size = paragraph.style.font_size;
                    output.styles.push(InlinePaint::span(
                        self.fonts,
                        self.pools,
                        paragraph,
                        &output.styles,
                        parent.paint,
                        style,
                        self.gradient(style.computed, text.color, font_size),
                    ));
                    let path = format!("{}[{index}].text", parent.path);
                    self.inline_parts(
                        &span.text,
                        output,
                        styles,
                        segments,
                        InlineParent {
                            tag: Some(child_tag),
                            paint,
                            link: if is_link { Some(tag) } else { parent.link },
                            element: if has_element {
                                Some(tag)
                            } else {
                                parent.element
                            },
                            lang,
                            path: &path,
                        },
                    )?;
                    continue;
                }
            };
            output.add_text(parent.tag, parent.paint, parent.link, parent.element)?;
            segments.push(segment);
        }
        Ok(())
    }

    /// Shapes the text of every pending leaf, in parallel, and sets the
    /// results in document order.
    pub(super) fn shape_pending(&mut self, parallel: Parallel<'_>) -> Result<(), Error> {
        let pending = std::mem::take(&mut self.pending);
        // The leaves, not the tree: box styles cannot be shared
        // between threads.
        let mut jobs = Vec::with_capacity(pending.len());
        let mut order = Vec::new();
        let generated = pending
            .iter()
            .filter(|job| job.reuse == ShapeReuse::GeneratedCell)
            .count();
        let reuse = generated >= SHAPE_SHARE_MIN_JOBS;
        if reuse {
            order.reserve_exact(pending.len());
            let mut scheduled = ShapeShareCache::new(generated);
            for job in &pending {
                let leaf = self.tree.text(job.id);
                let text = job.text.as_ref();
                if job.reuse == ShapeReuse::GeneratedCell
                    && text.len() <= SHAPE_SHARE_MAX_BYTES
                    && let Some(leaf) = leaf
                    && let Some(existing) =
                        scheduled.lookup_or_insert(leaf.shape_style(), text, jobs.len())
                {
                    order.push(existing);
                    continue;
                }
                order.push(jobs.len());
                jobs.push(ShapeJob {
                    leaf,
                    text,
                    ends: job.ends.as_deref(),
                });
            }
        } else {
            jobs.extend(pending.iter().map(|job| ShapeJob {
                leaf: self.tree.text(job.id),
                text: job.text.as_ref(),
                ends: job.ends.as_deref(),
            }));
        }
        let results = shape_all(&jobs, self.text, parallel);
        if reuse {
            self.apply_shapes(
                &pending,
                order.into_iter().map(|index| results[index].clone()),
            )
        } else {
            self.apply_shapes(&pending, results)
        }
    }

    fn apply_shapes(
        &mut self,
        pending: &[PendingText<'_>],
        results: impl IntoIterator<Item = Result<Shaped, Error>>,
    ) -> Result<(), Error> {
        for (job, shaped) in pending.iter().zip(results) {
            let shaped = shaped.map_err(|error| {
                error.at(match job.at {
                    PendingPath::Child { parent, index } => self.tree.child_path(parent, index),
                    PendingPath::Parent(parent) => self.tree.path(parent),
                })
            })?;
            if let Some(leaf) = self.tree.text_mut(job.id) {
                leaf.apply(shaped);
            }
        }
        Ok(())
    }

    /// Shapes every text with placeholders with its estimated values.
    pub(super) fn estimate_fields(&mut self) -> Result<(), Error> {
        for id in std::mem::take(&mut self.fields) {
            let text = match self.tree.text(id).and_then(|leaf| leaf.fields.as_ref()) {
                Some(field) => {
                    estimate(&self.tree, field).map_err(|error| error.at(self.tree.path(id)))?
                }
                None => continue,
            };
            if let Some(leaf) = self.tree.text_mut(id) {
                leaf.set_resolved(&mut self.typesetter, text)
                    .map_err(|error| error.at(self.tree.path(id)))?;
            }
        }
        Ok(())
    }

    pub(super) fn text_leaf(&mut self, id: TextStyleId, lang: Option<&str>) -> TextLeaf {
        let paragraph = self.prepared_paragraph(id, lang);
        TextLeaf::unshaped_with_prepared(self.fonts, self.pools.text(id), paragraph)
    }

    pub(super) fn prepared_paragraph(
        &mut self,
        id: TextStyleId,
        lang: Option<&str>,
    ) -> Arc<PreparedParagraph> {
        let language = match lang {
            None => 0,
            Some(lang) => match self.languages.get(lang) {
                Some(&language) => language,
                None => {
                    let language = self.languages.len() + 1;
                    self.languages.insert(lang.into(), language);
                    language
                }
            },
        };
        let text_style = self.pools.text(id);
        let paragraph = self
            .paragraphs
            .entry((id, language))
            .or_insert_with(|| prepare_paragraph(text_style, lang, self.fonts));
        Arc::clone(paragraph)
    }
}
