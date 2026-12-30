use crate::display::{DisplayItem, LinkTarget, VectorOp};
use crate::geometry::{Affine, Rect, TurnedRect};
use crate::notes::ICON_SIZE;
use crate::text::{FontInstance, FontRegistry, ShapedGlyph};

use super::super::content::outline::{self, OutlineNode};
use super::super::content::{Collector, LinkDestination, PageContent, uri};
use super::{Error, LayoutDocument};

impl LayoutDocument {
    /// Return the layout's paginated bookmarks as UTF-8 JSON.
    pub fn outline_json(&self) -> Result<Vec<u8>, Error> {
        if self.outline.len() > outline::MAX_OUTLINE_NODES {
            return Err(Error::Limit);
        }
        let mut roots = Vec::new();
        let mut path: Vec<(u8, OutlineNode)> = Vec::new();
        for entry in &self.outline {
            while path.last().is_some_and(|(level, _)| *level >= entry.level) {
                close_outline_node(&mut path, &mut roots);
            }
            let page = entry.position.page;
            let left = f64::from(entry.position.x);
            let top = f64::from(entry.position.y);
            path.push((
                entry.level,
                OutlineNode {
                    title: entry.title.clone(),
                    page: Some(page),
                    left: self
                        .pages
                        .get(page)
                        .filter(|_| left.is_finite())
                        .map(|page| left.max(0.0).min(f64::from(page.width))),
                    top: self
                        .pages
                        .get(page)
                        .filter(|_| top.is_finite())
                        .map(|page| top.max(0.0).min(f64::from(page.height))),
                    children: Vec::new(),
                },
            ));
        }
        while !path.is_empty() {
            close_outline_node(&mut path, &mut roots);
        }
        outline::encode(roots)
    }

    /// Extract selectable text and supported links from a zero-based layout page.
    pub fn page_content(&self, index: usize) -> Result<PageContent, Error> {
        let page = self.pages.get(index).ok_or(Error::PageNotFound)?;
        let size = (f64::from(page.width), f64::from(page.height));
        let mut collector = Collector::default();
        let fonts = self.fonts.registry();
        collector.charge_layout(page.items.len())?;
        let mut transform = Affine::IDENTITY;
        let mut outer_transforms = Vec::new();
        for item in &page.items {
            match item {
                DisplayItem::PushTransform(matrix) => {
                    outer_transforms.push(transform);
                    transform *= (*matrix).into();
                }
                DisplayItem::PopTransform => {
                    transform = outer_transforms.pop().ok_or(Error::InvalidLayout)?;
                }
                DisplayItem::Glyphs(run) => {
                    let run = page.glyphs.get(run);
                    positioned_text(
                        &mut collector,
                        fonts,
                        run.font,
                        run.size,
                        (run.x, run.baseline),
                        (run.text, run.glyphs),
                        transform,
                    )?;
                }
                DisplayItem::Image(image) => {
                    if let Some(svg) = self.assets.svg(image.asset) {
                        let (sx, sy) = (image.width / svg.width, image.height / svg.height);
                        if sx.is_normal() && sy.is_normal() {
                            let transform = transform
                                * Affine::translate((f64::from(image.x), f64::from(image.y)))
                                * Affine::scale_non_uniform(f64::from(sx), f64::from(sy));
                            svg_text(&mut collector, fonts, &svg.drawing.ops, transform)?;
                        }
                    }
                }
                _ => {}
            }
        }
        for link in &page.links {
            let destination = match &link.target {
                LinkTarget::Uri(href) => uri(href),
                LinkTarget::Anchor(name) => self.anchors.get(name.as_ref()).and_then(|position| {
                    let target = self.pages.get(position.page)?;
                    let x = f64::from(position.x);
                    let y = f64::from(position.y);
                    Some(LinkDestination::Page {
                        index: position.page,
                        left: x
                            .is_finite()
                            .then(|| x.max(0.0).min(f64::from(target.width))),
                        top: y
                            .is_finite()
                            .then(|| y.max(0.0).min(f64::from(target.height))),
                    })
                }),
            };
            if let Some(destination) = destination {
                collector.link(
                    super::rectangle(link.x, link.y, link.width, link.height),
                    destination,
                    size,
                )?;
            }
        }
        for area in &page.notes {
            collector.comment(
                area.note.text.clone(),
                super::rectangle(area.x, area.y, ICON_SIZE, ICON_SIZE),
                size,
            )?;
        }
        Ok(collector.finish())
    }
}

fn close_outline_node(path: &mut Vec<(u8, OutlineNode)>, roots: &mut Vec<OutlineNode>) {
    if let Some((_, node)) = path.pop() {
        match path.last_mut() {
            Some((_, parent)) => parent.children.push(node),
            None => roots.push(node),
        }
    }
}

fn positioned_text(
    collector: &mut Collector,
    fonts: &FontRegistry,
    instance: &FontInstance,
    size: f32,
    (x, baseline): (f32, f32),
    (text, glyphs): (&str, &[ShapedGlyph]),
    transform: Affine,
) -> Result<(), Error> {
    collector.charge_layout(glyphs.len())?;
    if text.trim().is_empty() {
        return Ok(());
    }
    let (ascent, descent) = fonts
        .face(instance.id)
        .map_or((0.8, 0.2), |face| (face.ascent, face.descent));
    let advance = glyphs
        .iter()
        .map(|glyph| f64::from(glyph.advance))
        .sum::<f64>();
    let (left, top) = (f64::from(x), f64::from(baseline - ascent * size));
    let area = Rect::new(
        left,
        top,
        left + advance * f64::from(size),
        top + f64::from((ascent + descent) * size),
    );
    let TurnedRect { rect, degrees } = TurnedRect::new(area, transform);
    collector.text(text.to_owned(), rect, degrees)
}

fn svg_text(
    collector: &mut Collector,
    fonts: &FontRegistry,
    ops: &[VectorOp],
    mut transform: Affine,
) -> Result<(), Error> {
    collector.charge_layout(ops.len())?;
    let mut stack = Vec::new();
    for op in ops {
        match op {
            VectorOp::PushTransform(affine) => {
                stack.push(transform);
                transform *= (*affine).into();
            }
            VectorOp::PushClip(_) | VectorOp::PushOpacity(_) => stack.push(transform),
            VectorOp::Pop => {
                transform = stack.pop().ok_or(Error::InvalidLayout)?;
            }
            VectorOp::Text(item) => {
                positioned_text(
                    collector,
                    fonts,
                    &item.font,
                    item.size,
                    (item.x, item.baseline),
                    (&item.text, &item.glyphs),
                    transform,
                )?;
            }
            _ => {}
        }
    }
    Ok(())
}
