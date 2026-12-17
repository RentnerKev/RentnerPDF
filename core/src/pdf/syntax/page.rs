//! Page-tree order, inherited attributes and the resources of a copied page.

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use super::object::{Array, Dict, FromObject, MaybeRef, ObjRef, Object, Stream};
use super::xref::Index;

/// A rectangle in PDF user-space coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    /// Minimum horizontal coordinate.
    pub x0: f64,
    /// Minimum vertical coordinate.
    pub y0: f64,
    /// Maximum horizontal coordinate.
    pub x1: f64,
    /// Maximum vertical coordinate.
    pub y1: f64,
}

impl FromObject for Rect {
    fn from_object(value: Object) -> Option<Self> {
        let mut coordinates = Array::from_object(value)?
            .iter::<f64>()
            .map(|n| f64::from(n as f32));
        let (x, y) = (coordinates.next()?, coordinates.next()?);
        let (u, v) = (coordinates.next()?, coordinates.next()?);
        Some(Self {
            x0: x.min(u),
            x1: x.max(u),
            y0: y.min(v),
            y1: y.max(v),
        })
    }
}

const A4: Rect = Rect {
    x0: 0.0,
    y0: 0.0,
    x1: 210.0 * (72.0 / 25.4),
    y1: 297.0 * (72.0 / 25.4),
};

#[derive(Clone, Default)]
struct Inherited {
    media_box: Option<Rect>,
    crop_box: Option<Rect>,
    rotate: Option<i32>,
    resources: Dict,
}

impl Inherited {
    fn at(&self, dict: &Dict) -> Self {
        Self {
            media_box: dict.get(b"MediaBox").or(self.media_box),
            crop_box: dict.get(b"CropBox").or(self.crop_box),
            rotate: dict.get(b"Rotate").or(self.rotate),
            resources: dict
                .get(b"Resources")
                .unwrap_or_else(|| self.resources.clone()),
        }
    }
}

/// The resource categories of a page or form, in serialization order.
pub(crate) const RESOURCE_CATEGORIES: [&[u8]; 7] = [
    b"ExtGState",
    b"Shading",
    b"Pattern",
    b"XObject",
    b"ColorSpace",
    b"Font",
    b"Properties",
];

/// A page's resource categories in serialization order.
pub fn import_resources(page: &Page) -> impl Iterator<Item = (&'static [u8], &Dict)> {
    RESOURCE_CATEGORIES.into_iter().zip(&page.resources)
}

/// The dictionary of every resource category, empty where it is missing.
pub(crate) fn resource_categories(resources: &Dict) -> [Dict; 7] {
    RESOURCE_CATEGORIES.map(|key| resources.get::<Dict>(key).unwrap_or_default())
}

/// Metadata and structure belonging to the source document are omitted when importing a page.
pub fn import_dict_key(key: &[u8]) -> bool {
    !matches!(
        key,
        b"Metadata"
            | b"StructParent"
            | b"OC"
            | b"AF"
            | b"PtData"
            | b"Ref"
            | b"LastModified"
            | b"PieceInfo"
            | b"StructParents"
            | b"OPI"
    )
}

/// A page with its inherited boxes, rotation and resource dictionaries.
pub struct Page {
    raw: Dict,
    media_box: Rect,
    crop_box: Rect,
    rotation: i32,
    user_unit: f64,
    resources: [Dict; 7],
    content: OnceLock<Option<Vec<u8>>>,
}

impl Page {
    fn new(raw: Dict, inherited: &Inherited) -> Self {
        let attrs = inherited.at(&raw);
        let media_box = attrs.media_box.unwrap_or(A4);
        let crop_box = attrs.crop_box.unwrap_or(media_box);
        // UserUnit belongs to this page, unlike the inherited boxes and rotation.
        let user_unit = raw
            .get::<f64>(b"UserUnit")
            .filter(|&unit| unit > 0.0 && unit <= 75_000.0)
            .unwrap_or(1.0);
        let rotate = attrs.rotate.unwrap_or_default().rem_euclid(360);
        let rotation = if matches!(rotate, 90 | 180 | 270) {
            rotate
        } else {
            0
        };
        let resources = resource_categories(&attrs.resources);
        Self {
            raw,
            media_box,
            crop_box,
            rotation,
            user_unit,
            resources,
            content: OnceLock::new(),
        }
    }

    /// Returns the page dictionary.
    pub fn raw(&self) -> &Dict {
        &self.raw
    }

    /// The category dictionaries used when constructing native typed resource views.
    pub fn resources(&self) -> &[Dict; 7] {
        &self.resources
    }
    /// Returns the inherited media box.
    pub fn media_box(&self) -> Rect {
        self.media_box
    }
    /// Returns the crop box, defaulting to the media box.
    pub fn crop_box(&self) -> Rect {
        self.crop_box
    }
    /// Returns the page rotation in clockwise degrees.
    pub fn rotation(&self) -> i32 {
        self.rotation
    }

    pub(crate) fn user_unit(&self) -> f64 {
        self.user_unit
    }

    pub(crate) fn clipped_box(&self) -> Rect {
        let x0 = self.crop_box.x0.max(self.media_box.x0);
        let y0 = self.crop_box.y0.max(self.media_box.y0);
        Rect {
            x0,
            y0,
            x1: self.crop_box.x1.min(self.media_box.x1).max(x0),
            y1: self.crop_box.y1.min(self.media_box.y1).max(y0),
        }
    }

    /// Returns the viewer/renderer initial affine transform for this page without
    /// constructing interpreter resource maps.
    pub(crate) fn initial_transform(&self, invert_y: bool) -> crate::geometry::Affine {
        use crate::geometry::Affine;

        let crop_box = self.clipped_box();
        let (_, base_height) = self.base_dimensions();
        let (width, height) = self.render_dimensions();
        let horizontal = Affine::new([0.0, 1.0, -1.0, 0.0, 0.0, 0.0])
            * Affine::translate((0.0, -f64::from(width)));
        let flipped_horizontal = Affine::translate((0.0, f64::from(height)))
            * Affine::new([0.0, -1.0, 1.0, 0.0, 0.0, 0.0]);
        let rotation = match self.rotation {
            90 => {
                if invert_y {
                    horizontal
                } else {
                    flipped_horizontal
                }
            }
            180 => Affine::scale(-1.0) * Affine::translate((-f64::from(width), -f64::from(height))),
            270 => {
                if invert_y {
                    flipped_horizontal
                } else {
                    horizontal
                }
            }
            _ => Affine::IDENTITY,
        };
        let inversion = if invert_y {
            Affine::new([1.0, 0.0, 0.0, -1.0, 0.0, f64::from(base_height)])
        } else {
            Affine::IDENTITY
        };
        rotation
            * inversion
            * Affine::scale(self.user_unit)
            * Affine::translate((-crop_box.x0, -crop_box.y0))
    }

    /// Returns the clipped page width and height in points before rotation.
    pub fn base_dimensions(&self) -> (f32, f32) {
        let rect = self.clipped_box();
        let mut width = ((rect.x1 - rect.x0) * self.user_unit) as f32;
        let mut height = ((rect.y1 - rect.y0) * self.user_unit) as f32;
        if width <= 1.0 / 4096.0 || height <= 1.0 / 4096.0 {
            (width, height) = (A4.x1 as f32, A4.y1 as f32);
        }
        (width.max(1.0), height.max(1.0))
    }

    /// Returns the clipped page width and height in points after rotation.
    pub fn render_dimensions(&self) -> (f32, f32) {
        let dimensions = self.base_dimensions();
        if matches!(self.rotation, 90 | 270) {
            (dimensions.1, dimensions.0)
        } else {
            dimensions
        }
    }

    /// Map the visible crop to rotated points in PDF coordinates.
    pub fn form_matrix(&self) -> [f32; 6] {
        self.initial_transform(false).as_coeffs().map(|v| v as f32)
    }

    /// Returns the decoded page content, joining multiple streams in drawing order.
    pub fn page_stream(&self) -> Option<&[u8]> {
        self.content
            .get_or_init(|| match self.raw.get::<Object>(b"Contents")? {
                Object::Stream(stream) => stream.decoded(),
                Object::Array(array) => {
                    let mut joined = Vec::new();
                    for stream in array.iter::<Stream>() {
                        if let Some(data) = stream.decoded() {
                            joined.extend_from_slice(&data);
                            joined.push(b' ');
                        }
                    }
                    Some(joined)
                }
                _ => None,
            })
            .as_deref()
    }
}

struct Frame {
    children: Box<dyn Iterator<Item = MaybeRef<Object>>>,
    inherited: Inherited,
}

impl Frame {
    fn new(node: &Dict, inherited: &Inherited) -> Option<Self> {
        let children = Box::new(node.get::<Array>(b"Kids")?.raw_iter());
        Some(Self {
            children,
            inherited: inherited.at(node),
        })
    }
}

pub(crate) fn read(index: &Arc<Index>, catalog: &Dict) -> Option<Vec<Page>> {
    let mut pages = Vec::new();
    let mut visited = HashSet::<ObjRef>::new();
    let root = catalog.get::<Dict>(b"Pages");
    let empty = Inherited::default();
    if let Some(first) = root.as_ref().and_then(|d| Frame::new(d, &empty)) {
        if let Some(id) = catalog.get_ref(b"Pages") {
            visited.insert(id);
        }
        let mut frames = vec![first];
        while let Some(frame) = frames.last_mut() {
            let Some(child) = frame.children.next() else {
                frames.pop();
                continue;
            };
            let dict = match child {
                MaybeRef::NotRef(value) => Dict::from_object(value),
                MaybeRef::Ref(id) if visited.insert(id) => index.get(id),
                _ => None,
            };
            let Some(dict) = dict else {
                if super::xref::has_missing() {
                    return None;
                }
                continue;
            };
            if dict.name_eq(b"Type", b"Pages") {
                if let Some(next) = Frame::new(&dict, &frame.inherited) {
                    frames.push(next);
                }
            } else {
                pages.push(Page::new(dict, &frame.inherited));
            }
        }
        return Some(pages);
    }

    if super::xref::has_missing() {
        return None;
    }

    // Recover source order for damaged page trees with individually readable pages.
    for id in index.ids_in_file_order() {
        if let Some(dict) = index.get::<Dict>(id)
            && dict.get_raw::<Object>(b"Contents").is_some()
        {
            pages.push(Page::new(dict, &empty));
        }
    }
    (!pages.is_empty()).then_some(pages)
}
