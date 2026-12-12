//! Destinations: places in the document that links, outlines and name trees point to.

use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::geometry::Point;
use crate::pdf::error::{Error, Result};
use crate::pdf::page::page_root_transform;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::writer::{Obj, Ref, Str};

/// A destination.
#[derive(Debug, Clone, Hash, Eq, PartialEq)]
pub enum Destination {
    /// A destination that names a position on a page.
    Xyz(XyzDestination),
    /// A destination with a name, which is registered in the name tree of the catalog.
    Named(NamedDestination),
}

impl Destination {
    /// Writes the destination as the value `obj`.
    pub(crate) fn serialize(&self, ser: &mut Serializer, obj: Obj<'_>) -> Result<()> {
        match self {
            Self::Xyz(xyz) => {
                let reference = ser.register_xyz_destination(xyz.clone());
                obj.primitive(reference);
                Ok(())
            }
            Self::Named(named) => named.serialize(ser, obj),
        }
    }
}

/// A destination that is registered under a name.
///
/// Registering the same name with a different position is an error; registering it again with
/// the same position is allowed.
#[derive(Clone, Debug, Hash, Eq, PartialEq)]
pub struct NamedDestination {
    pub(crate) name: Arc<String>,
    pub(crate) xyz_dest: Arc<XyzDestination>,
}

impl From<NamedDestination> for Destination {
    fn from(value: NamedDestination) -> Self {
        Self::Named(value)
    }
}

impl NamedDestination {
    /// A named destination with a position.
    pub fn new(name: String, xyz_dest: XyzDestination) -> Self {
        Self {
            name: Arc::new(name),
            xyz_dest: Arc::new(xyz_dest),
        }
    }

    fn serialize(&self, ser: &mut Serializer, obj: Obj<'_>) -> Result<()> {
        ser.register_named_destination(self.clone())
            .ok_or_else(|| Error::DuplicateNamedDestination(Arc::clone(&self.name)))?;
        obj.primitive(Str(self.name.as_bytes()));
        Ok(())
    }
}

#[derive(Debug, PartialEq)]
struct XyzDestRepr {
    page_index: usize,
    point: Point,
}

impl Eq for XyzDestRepr {}

impl Hash for XyzDestRepr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.page_index.hash(state);
        self.point.x.to_bits().hash(state);
        self.point.y.to_bits().hash(state);
    }
}

/// A destination that is a position on a page, in the coordinates of the surface of the page.
/// The viewer keeps its zoom.
#[derive(Clone, Hash, PartialEq, Eq, Debug)]
pub struct XyzDestination(Arc<XyzDestRepr>);

impl From<XyzDestination> for Destination {
    fn from(value: XyzDestination) -> Self {
        Self::Xyz(value)
    }
}

impl XyzDestination {
    /// A destination on the page with the given index.
    pub fn new(page_index: usize, point: Point) -> Self {
        Self(Arc::new(XyzDestRepr { page_index, point }))
    }

    fn write(&self, ser: &mut Serializer, root: Ref) {
        let Some(page) = ser.page_infos.get(self.0.page_index) else {
            ser.report_misuse("a destination points to a page that does not exist");
            return;
        };
        let (page_ref, height) = (page.reference, page.surface_height);
        let (x, y) = page_root_transform(height).map(self.0.point.x as f32, self.0.point.y as f32);
        let mut chunk = ser.new_chunk();
        chunk.destination(root).page(page_ref).xyz(x, y, None);
        ser.chunk(Section::Destinations).extend(&chunk);
    }
}

impl Cacheable for XyzDestination {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        // Destinations are written when all pages are known.
        ser.xyz_destinations.push((root, self));
    }
}

impl Serializer {
    /// Registers a destination; equal destinations share an object.
    pub(crate) fn register_xyz_destination(&mut self, destination: XyzDestination) -> Ref {
        self.register(destination)
    }

    /// Registers a named destination. `None` if the name exists with another position.
    pub(crate) fn register_named_destination(&mut self, named: NamedDestination) -> Option<Ref> {
        if let Some((reference, existing)) = self.named_destinations.get(named.name.as_ref()) {
            return (existing == named.xyz_dest.as_ref()).then_some(*reference);
        }
        let reference = self.register_xyz_destination((*named.xyz_dest).clone());
        self.named_destinations.insert(
            Arc::clone(&named.name),
            (reference, (*named.xyz_dest).clone()),
        );
        Some(reference)
    }

    /// Writes the destinations that were registered.
    pub(crate) fn serialize_xyz_destinations(&mut self) {
        for (reference, destination) in std::mem::take(&mut self.xyz_destinations) {
            destination.write(self, reference);
        }
    }
}
