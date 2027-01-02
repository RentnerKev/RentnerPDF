//! The boxes of content nodes, their images and their styles.

use std::borrow::Cow;
use std::num::NonZeroU32;
use std::rc::Rc;
use std::sync::Arc;

use super::node::{BoxChildren, BoxExtras, BoxId, BoxKind, BoxNode, Breaks, FieldLeaf};
use super::sharing::ShapeReuse;
use super::{Builder, InlineParent, PendingPath, PendingText, PreparedBox, PreparedKey, StyleKey};
use crate::error::{Error, ErrorCode};
use crate::forms::{FieldBox, is_block};
use crate::ir::{Field, MarkerSet, Node, TextContent};
use crate::layout::background::{BackgroundImage, NaturalSize};
use crate::layout::box_style::{BoxStyle, Display, NodeRole, StyleInput, convert};
use crate::layout::fields::{FieldText, ResolvedText, Segment};
use crate::layout::flow::Flow;
use crate::layout::geometry::Layout;
use crate::layout::image::{ImageLeaf, Natural, Tint};
use crate::layout::inline::InlineContent;
use crate::layout::paint_style::{Decoration, fill};
use crate::layout::structure::BoxTag;
use crate::navigation;
use crate::style::{
    ColumnRole, ComputedId, Direction, Gradient, LengthOrAuto, NodeStyle, ObjectFit,
    ObjectPosition, Position, Rgba,
};
use crate::text::{ParagraphStyle, TextDirection};

impl Builder<'_> {
    pub(super) fn children<'s>(
        &mut self,
        parent: BoxId,
        children: &[Node],
        styles: &mut impl Iterator<Item = &'s NodeStyle>,
        lang: Option<&str>,
    ) -> Result<(), Error> {
        let mut ids = Vec::with_capacity(children.len());
        for (index, child) in children.iter().enumerate() {
            // The box with the content of `child`, where that is not its own.
            let mut content = None;
            let style = styles.next().ok_or_else(|| {
                Error::new(ErrorCode::Internal, "styles and IR nodes are out of step")
            })?;
            let id = match child {
                Node::View(view) => {
                    let lang = view.lang.as_deref().or(lang);
                    let (kind, field) = match view.field.as_deref() {
                        Some(field) => {
                            let (kind, field) = self.form_field(field, style, lang)?;
                            (kind, Some(field))
                        }
                        None => (BoxKind::Container, None),
                    };
                    let role = NodeRole::Container;
                    let id = self.push(style, role, Some(parent), index, kind)?;
                    self.background(id, view.background, style)?;
                    self.box_notes(id, &view.notes)?;
                    if field.is_some() {
                        self.tree.node_mut(id).extras_mut().field = field;
                    }
                    self.markers(id, &view.markers, None);
                    if let Some(marker) = style.marker {
                        self.list_mark(id, marker, lang)?;
                    }
                    self.children(id, &view.children, styles, lang)?;
                    id
                }
                Node::Text(text) => {
                    let Some(text_style) = style.text else {
                        return Err(Error::new(
                            ErrorCode::Internal,
                            "text node without text style",
                        )
                        .at(self.tree.child_path(parent, index)));
                    };
                    let lang = text.lang.as_deref().or(lang);
                    let mut leaf = self.text_leaf(text_style, lang);
                    let has_fields = text.text.has_fields();
                    let segments = if let Some(inline) = style.inline {
                        let mut content = InlineContent::new(&leaf, style.visible);
                        let mut segments = Vec::new();
                        self.inline_parts(
                            &text.text,
                            &mut content,
                            &mut self.pools.inline(inline).iter(),
                            &mut segments,
                            InlineParent {
                                tag: None,
                                paint: 0,
                                link: None,
                                element: None,
                                lang,
                                path: ".text",
                            },
                        )
                        .map_err(|error| error.at(self.tree.child_path(parent, index)))?;
                        if leaf.paragraph.truncation.is_active() {
                            content.add_ellipsis()?;
                        }
                        leaf.inline = Some(Arc::new(content));
                        Some(segments.into_boxed_slice())
                    } else {
                        self.segments(&text.text)
                    };
                    let has_references = segments.as_ref().is_some_and(|segments| {
                        segments
                            .iter()
                            .any(|segment| matches!(segment, Segment::PageReference(..)))
                    });
                    // Texts with placeholders are shaped with estimates once
                    // the tree is built; all others with the pending texts.
                    let initial = if has_fields {
                        leaf.fields = segments.map(|segments| {
                            Box::new(FieldText {
                                segments,
                                template: self.template,
                                inline: leaf.inline.is_some(),
                                current: ResolvedText::default(),
                            })
                        });
                        None
                    } else if let Some(segments) = segments {
                        Some(
                            ResolvedText::inline_literals(&segments, self.tree.max_text_bytes)
                                .map_err(|error| error.at(self.tree.child_path(parent, index)))?,
                        )
                    } else {
                        Some(ResolvedText {
                            text: text.text.literal(),
                            ends: None,
                        })
                    };
                    let kind = BoxKind::Text(self.tree.push_text(leaf)?);
                    let (outer, id) = if style.columns == ColumnRole::Container {
                        self.text_in_columns(style, parent, index, kind)?
                    } else {
                        let id = self.push(style, NodeRole::Text, Some(parent), index, kind)?;
                        (id, id)
                    };
                    content = Some(id);
                    // The path of an error needs the node's place in the tree.
                    if let Some(initial) = initial {
                        self.pending.push(PendingText {
                            id,
                            text: Cow::Owned(initial.text),
                            ends: initial.ends.map(Vec::into_boxed_slice),
                            reuse: ShapeReuse::Independent,
                            at: PendingPath::Child { parent, index },
                        });
                    }
                    if has_fields {
                        self.fields.push(id);
                        match self.region {
                            Some(region) => {
                                if let Some(region) = self.tree.regions.get_mut(region) {
                                    region.dynamic = true;
                                }
                            }
                            None => {
                                self.tree.body_fields.push(id);
                                self.mark_dynamic(id);
                            }
                        }
                    }
                    if has_references {
                        self.tree.reference_fields.push(id);
                    }
                    self.markers(id, &text.markers, Some(&text.text));
                    if let Some(marker) = style.marker {
                        self.list_mark(outer, marker, lang)?;
                    }
                    outer
                }
                Node::Image(image) => {
                    let asset = self.assets.raster(image.asset).ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "image asset was not loaded")
                    })?;
                    let natural = Natural {
                        // At most 2^32 pixels per side; f32 keeps 24
                        // significant bits, more than layout needs.
                        width: asset.width as f32,
                        height: asset.height as f32,
                        fit: ObjectFit::Fill,
                        position: ObjectPosition::CENTER,
                        tint: None,
                    };
                    self.image_box(parent, index, style, image.asset, &natural, &image.markers)?
                }
                Node::Svg(svg) => {
                    let asset = self.assets.svg(svg.asset).ok_or_else(|| {
                        Error::new(ErrorCode::Internal, "SVG asset was not loaded")
                    })?;
                    let color = self.pools.color(style.color);
                    // A black drawing in black text needs no other color.
                    // Drawn as an SVG, the pages of a document share it.
                    let tint = (svg.tinted == Some(true))
                        .then(|| asset.drawing.only_fill())
                        .flatten()
                        .filter(|(_, own)| color != Rgba::BLACK || !own.is_black())
                        .map(|(path, own)| Tint {
                            path: Arc::clone(path),
                            rule: own.rule,
                            fill: fill(color),
                            overflows: !path.is_within(asset.width, asset.height),
                        });
                    let natural = Natural {
                        width: asset.width,
                        height: asset.height,
                        fit: asset.fit,
                        position: asset.position,
                        tint,
                    };
                    self.image_box(parent, index, style, svg.asset, &natural, &svg.markers)?
                }
                Node::Table(table) => self.table(parent, index, table, style, styles, lang)?,
            };
            let node = self.tree.node_mut(content.unwrap_or(id));
            let visible_text = |text: &TextContent| {
                let spans = style.inline.map_or(&[][..], |id| self.pools.inline(id));
                text.visible_literal(style.visible, spans.iter().map(|span| span.visible))
            };
            if let Some(nav) = navigation::of(child, visible_text) {
                node.extras_mut().nav = Some(nav);
            }
            if self.tagged {
                node.extras_mut().tag = Some(Box::new(BoxTag::of(child)));
            }
            ids.push((id, self.pools.computed(style.computed).order.unwrap_or(0)));
        }
        let parent_node = self.tree.node_mut(parent);
        if matches!(parent_node.style.display, Display::Flex | Display::Grid) {
            // `order` changes the order-modified document order of flex and grid items.
            ids.sort_by_key(|&(_, order)| order);
        }
        parent_node.children = ids.into_iter().map(|(id, _)| id).collect();
        Ok(())
    }

    /// The box of a form field: with its children for a button, otherwise as
    /// large as the lines of text that the field shows.
    fn form_field(
        &mut self,
        field: &Field,
        style: &NodeStyle,
        lang: Option<&str>,
    ) -> Result<(BoxKind, Arc<FieldBox>), Error> {
        let text = style
            .text
            .ok_or_else(|| Error::new(ErrorCode::Internal, "form field without text style"))?;
        let paragraph = self.prepared_paragraph(text, lang);
        let shown = &paragraph.style;
        let size = shown.font_size;
        let line_height = shown.line_height.resolve(size);
        let rows = match field {
            Field::Button(_) => None,
            Field::Checkbox(_) | Field::Radio(_) => Some(0),
            Field::Text(text) if text.multiline => Some(text.rows.unwrap_or(3)),
            Field::Text(_) | Field::Select(_) => Some(1),
            Field::List(list) => {
                let options = u32::try_from(list.options.len()).unwrap_or(u32::MAX);
                Some(list.rows.unwrap_or(options.min(4)))
            }
        };
        let kind = match rows {
            None => BoxKind::Container,
            Some(rows) => {
                let face = paragraph
                    .chain
                    .primary()
                    .and_then(|primary| self.fonts.face(primary.id));
                let (ascent, descent) = face.map_or((0.8, 0.2), |face| (face.ascent, face.descent));
                // A box to tick has its size from its style. It is in the
                // middle of the line of text beside it.
                let (width, line_height) = if rows == 0 {
                    (0.0, 0.0)
                } else {
                    (size, line_height)
                };
                BoxKind::Field(Box::new(FieldLeaf {
                    min_width: width * 4.0,
                    width: width * 12.0,
                    height: line_height * rows as f32,
                    baseline: Some((line_height + (ascent - descent) * size) / 2.0),
                    is_centered: !is_block(field),
                }))
            }
        };
        let field = Arc::new(FieldBox {
            field: field.clone(),
            text: ParagraphStyle {
                direction: match style.direction {
                    Direction::Ltr => TextDirection::Ltr,
                    Direction::Rtl => TextDirection::Rtl,
                },
                ..shown.clone()
            },
            fill: fill(self.pools.color(style.color)),
        });
        Ok((kind, field))
    }

    /// The boxes of text node `index` of `parent`, whose lines flow in
    /// columns: one with the columns and the style of the node, and one with
    /// its text, `kind`, that is all its content.
    fn text_in_columns(
        &mut self,
        style: &NodeStyle,
        parent: BoxId,
        index: usize,
        kind: BoxKind,
    ) -> Result<(BoxId, BoxId), Error> {
        let outer = self.push(
            style,
            NodeRole::Container,
            Some(parent),
            index,
            BoxKind::Container,
        )?;
        let plain = NodeStyle {
            computed: ComputedId::UNSTYLED,
            columns: ColumnRole::Inside,
            ..*style
        };
        let text = self.push(&plain, NodeRole::Text, Some(outer), index, kind)?;
        // It stands for the same node of the document.
        self.tree.node_mut(text).extras_mut().generated = Some("");
        self.tree.node_mut(outer).children = std::iter::once(text).collect();
        Ok((outer, text))
    }

    /// The box of image or SVG node `index` of `parent`, showing `asset` at
    /// its `natural` size.
    fn image_box(
        &mut self,
        parent: BoxId,
        index: usize,
        style: &NodeStyle,
        asset: u32,
        natural: &Natural,
        markers: &[MarkerSet],
    ) -> Result<BoxId, Error> {
        let leaf = ImageLeaf::new(asset, natural, self.pools.computed(style.computed));
        let id = self.push(
            style,
            NodeRole::Image,
            Some(parent),
            index,
            BoxKind::Image(Box::new(leaf)),
        )?;
        self.markers(id, markers, None);
        Ok(id)
    }

    pub(super) fn push(
        &mut self,
        style: &NodeStyle,
        role: NodeRole,
        parent: Option<BoxId>,
        child_index: usize,
        kind: BoxKind,
    ) -> Result<BoxId, Error> {
        let prepared = self.prepare_box(style, role);
        self.push_prepared(&prepared, parent, child_index, kind)
    }

    /// The gradient behind boxes and spans of a computed style, resolved
    /// once for each text color and font size.
    pub(super) fn gradient(
        &mut self,
        id: ComputedId,
        color: Rgba,
        font_size: f32,
    ) -> Option<Arc<Gradient>> {
        let pools = self.pools;
        let style = pools.computed(id).gradient.as_deref()?;
        let key = [color.r, color.g, color.b, color.a, font_size].map(f32::to_bits);
        self.gradients
            .entry((id, key))
            .or_insert_with(|| style.resolve(color, font_size).map(Arc::new))
            .clone()
    }

    /// The image `asset` behind the node with the style `style`.
    pub(super) fn background_image(
        &self,
        asset: Option<u32>,
        style: &NodeStyle,
    ) -> Result<Option<Arc<BackgroundImage>>, Error> {
        let Some(asset) = asset else {
            return Ok(None);
        };
        let natural = if let Some(svg) = self.assets.svg(asset) {
            NaturalSize::of_svg(svg)
        } else if let Some(image) = self.assets.raster(asset) {
            // At most 2^32 pixels per side; f32 keeps 24 significant bits.
            NaturalSize::of_raster([image.width as f32, image.height as f32])
        } else {
            return Err(Error::new(
                ErrorCode::Internal,
                "background image was not loaded",
            ));
        };
        let placed = self.pools.computed(style.computed).background.as_deref();
        let image = BackgroundImage::new(asset, natural, placed, style.font_size);
        Ok(Some(Arc::new(image)))
    }

    /// Puts the image `asset` behind box `id` with the style `style`.
    #[inline]
    pub(super) fn background(
        &mut self,
        id: BoxId,
        asset: Option<u32>,
        style: &NodeStyle,
    ) -> Result<(), Error> {
        if asset.is_some() {
            let image = self.background_image(asset, style)?;
            // Boxes of the same style share the rest of their decoration.
            let decoration = &mut self.tree.node_mut(id).decoration;
            let mut own = decoration.as_deref().cloned().unwrap_or_default();
            own.image = image;
            *decoration = Some(Rc::new(own));
        }
        Ok(())
    }

    /// What the style of a box decides about it. Page roots are prepared for
    /// themselves, see [`Self::box_style`].
    pub(super) fn prepare_box(&mut self, style: &NodeStyle, role: NodeRole) -> Rc<PreparedBox> {
        let Some(key) = style_key(style, role) else {
            return Rc::new(self.convert_box(style, role));
        };
        let key = PreparedKey {
            style: key,
            color: style.color,
            widows: style.widows,
            orphans: style.orphans,
            in_column: style.columns == ColumnRole::Inside,
            visible: style.visible,
        };
        if let Some(prepared) = self.prepared.get(&key) {
            return Rc::clone(prepared);
        }
        let prepared = Rc::new(self.convert_box(style, role));
        self.prepared.insert(key, Rc::clone(&prepared));
        prepared
    }

    fn convert_box(&mut self, style: &NodeStyle, role: NodeRole) -> PreparedBox {
        let box_style = self.box_style(style, role);
        let computed = self.pools.computed(style.computed);
        let relative = (computed.position == Some(Position::Relative)).then(|| {
            let inset = &computed.inset;
            [inset.top, inset.right, inset.bottom, inset.left]
                .map(|side| side.unwrap_or(LengthOrAuto::Auto))
        });
        let decoration = if matches!(role, NodeRole::Root { .. }) {
            // The page background repeats on every page; the template paints it.
            None
        } else {
            let color = self.pools.color(style.color);
            let gradient = self.gradient(style.computed, color, style.font_size);
            Some(Decoration::new(
                computed,
                color,
                style.font_size,
                &box_style,
                gradient,
            ))
            .filter(Decoration::is_needed)
            .map(Rc::new)
        };
        PreparedBox {
            style: box_style,
            breaks: Breaks::from_style(style, computed),
            decoration,
            font_size: style.font_size,
            visible: style.visible,
            relative,
        }
    }

    pub(super) fn push_prepared(
        &mut self,
        prepared: &PreparedBox,
        parent: Option<BoxId>,
        child_index: usize,
        kind: BoxKind,
    ) -> Result<BoxId, Error> {
        let id = BoxId::from_index(self.tree.nodes.len());
        // Keep the saturated encoding out of the arena.
        if id.0 == NonZeroU32::MAX {
            return Err(Error::new(
                ErrorCode::LimitExceeded,
                "too many layout boxes",
            ));
        }
        self.tree.nodes.push(BoxNode {
            style: Rc::clone(&prepared.style),
            kind,
            children: BoxChildren::Empty,
            parent,
            child_index: u32::try_from(child_index).unwrap_or(u32::MAX),
            content_offset: 0.0,
            breaks: prepared.breaks,
            decoration: prepared.decoration.clone(),
            font_size: prepared.font_size,
            layout: Layout::default(),
            flow: Flow::default(),
            dynamic: false,
            visible: prepared.visible,
            holds_ratio: false,
            extras: prepared.relative.map(|relative| {
                Box::new(BoxExtras {
                    relative: Some(Box::new(relative)),
                    ..BoxExtras::default()
                })
            }),
        });
        if prepared.style.aspect_ratio.is_some() {
            self.mark_ratio(id);
        }
        Ok(id)
    }

    /// The layout style of a box, shared with every earlier box converted
    /// from the same inputs. Conversion is a pure function of them; a
    /// `calc()` length gets one entry in the calc table for all boxes that
    /// share the style, with the same value. Page roots are converted for
    /// themselves: their style carries the page size and is changed later.
    pub(super) fn box_style(&mut self, style: &NodeStyle, role: NodeRole) -> Rc<BoxStyle> {
        let input = StyleInput {
            style: self.pools.computed(style.computed),
            font_size: style.font_size,
            role,
            direction: style.direction,
            may_have_columns: style.columns == ColumnRole::Container,
        };
        let Some(key) = style_key(style, role) else {
            return Rc::new(convert(&input));
        };
        if let Some(shared) = self.box_styles.get(&key) {
            return Rc::clone(shared);
        }
        let converted = Rc::new(convert(&input));
        self.tree.has_content_sizes |=
            converted.aspect_ratio.is_some() || converted.has_content_limits();
        self.tree.has_transforms |= converted.transform.is_some();
        self.tree.has_opacities |= converted.opacity < 1.0;
        self.tree.has_baselines |= converted.aligns_baselines();
        self.box_styles.insert(key, Rc::clone(&converted));
        converted
    }
}

/// The key of the style of a box; `None` for page roots.
fn style_key(style: &NodeStyle, role: NodeRole) -> Option<StyleKey> {
    let role = match role {
        NodeRole::Root { .. } => return None,
        NodeRole::Container => 0,
        NodeRole::Text => 1,
        NodeRole::Image => 2,
        NodeRole::TablePart => 3,
        NodeRole::Table => 4,
    };
    Some(StyleKey {
        computed: style.computed,
        font_size: style.font_size.to_bits(),
        role,
        direction: style.direction,
        may_have_columns: style.columns == ColumnRole::Container,
    })
}
