//! The areas of a page's opacity groups. A group needs a layer of its own,
//! which only has to be as large as what the group draws.

use super::shadow::shadow_area;
use super::{Error, Painter, rectangle};
use crate::display::{DisplayItem, DisplayPage, GlyphRunRef};
use crate::geometry::{Affine, Rect, Shape};

/// The slant of a synthetic oblique, as in PDF output.
const SHEAR: f64 = 0.249_328;

/// `transform` with the synthetic slant of `run`, which keeps its baseline.
pub(super) fn run_transform(run: &GlyphRunRef<'_>, transform: Affine) -> Affine {
    if run.synthesis.style() {
        let baseline = f64::from(run.baseline);
        transform * Affine::new([1.0, 0.0, -SHEAR, 1.0, SHEAR * baseline, 0.0])
    } else {
        transform
    }
}

/// The line width of a synthetic bold.
pub(super) fn bold_width(run: &GlyphRunRef<'_>) -> f32 {
    run.size / 32.0
}

impl Painter<'_> {
    /// The area on the canvas of each opacity group of `page`, in the order
    /// in which they start.
    pub(super) fn group_areas(
        &mut self,
        page: &DisplayPage,
        mut transform: Affine,
    ) -> Result<Vec<Rect>, Error> {
        let mut areas = Vec::new();
        let mut outer_transforms = Vec::new();
        // The open groups with what they have drawn so far.
        let mut open: Vec<(usize, Option<Rect>)> = Vec::new();
        for item in &page.items {
            let area = match item {
                DisplayItem::PushOpacity(_) => {
                    open.push((areas.len(), None));
                    areas.push(Rect::ZERO);
                    continue;
                }
                DisplayItem::PopOpacity => {
                    let (index, area) = open.pop().ok_or(Error::InvalidLayout)?;
                    if let (Some(slot), Some(area)) = (areas.get_mut(index), area) {
                        *slot = area;
                    }
                    area
                }
                DisplayItem::PushTransform(matrix) => {
                    outer_transforms.push(transform);
                    transform *= (*matrix).into();
                    continue;
                }
                DisplayItem::PopTransform => {
                    transform = outer_transforms.pop().ok_or(Error::InvalidLayout)?;
                    continue;
                }
                _ if open.is_empty() => continue,
                DisplayItem::Rect(item) => Some(transform.transform_rect_bbox(rectangle(
                    item.x,
                    item.y,
                    item.width,
                    item.height,
                ))),
                DisplayItem::Image(item) => Some(transform.transform_rect_bbox(rectangle(
                    item.x,
                    item.y,
                    item.width,
                    item.height,
                ))),
                DisplayItem::Tiles(item) => Some(transform.transform_rect_bbox(rectangle(
                    item.area.x,
                    item.area.y,
                    item.area.width,
                    item.area.height,
                ))),
                DisplayItem::Path(item) => crate::output::vector_path(&item.path)
                    .map(|path| transform.transform_rect_bbox(path.bounding_box())),
                DisplayItem::Gradient(item) => crate::output::vector_path(&item.path)
                    .map(|path| transform.transform_rect_bbox(path.bounding_box())),
                DisplayItem::Shadow(item) => Some(transform.transform_rect_bbox(shadow_area(item))),
                DisplayItem::Stroke(item) => crate::output::vector_path(&item.path).map(|path| {
                    // Miters reach at most this far with their limit of 4.
                    let reach = f64::from(item.width) * 2.0;
                    transform.transform_rect_bbox(path.bounding_box().inflate(reach, reach))
                }),
                DisplayItem::Glyphs(run) => {
                    let run = page.glyphs.get(run);
                    let path =
                        self.glyphs(run.font, run.glyphs, (run.x, run.baseline), run.size)?;
                    let reach = f64::from(bold_width(&run));
                    (!path.elements().is_empty()).then(|| {
                        run_transform(&run, transform)
                            .transform_rect_bbox(path.bounding_box().inflate(reach, reach))
                    })
                }
                DisplayItem::PdfPage(_) | DisplayItem::PushClip(_) | DisplayItem::PopClip => None,
            };
            if let (Some(area), Some((_, group))) = (area, open.last_mut()) {
                *group = Some(group.map_or(area, |group| group.union(area)));
            }
        }
        Ok(areas)
    }
}
