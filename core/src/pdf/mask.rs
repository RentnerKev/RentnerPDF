//! Alpha and luminosity masks.

use crate::geometry::matrix::Bounds;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::writer::{Finish, Name, Ref};
use crate::pdf::xobject::{GroupColorSpace, XObject};

/// A soft mask. It is applied with `Surface::push_mask` and affects everything drawn until
/// the matching `pop`.
#[derive(PartialEq, Eq, Debug, Hash, Clone)]
pub struct Mask {
    pub(crate) stream: Stream,
    pub(crate) mask_type: MaskType,
    pub(crate) custom_bbox: Option<Bounds>,
    pub(crate) group_color_space: GroupColorSpace,
}

impl Mask {
    /// A mask from a stream.
    ///
    /// The stream should be drawn with the same transform as the content it masks. A
    /// luminosity mask uses the luminosity of the stream's content as the alpha of the masked
    /// content; an alpha mask uses its alpha.
    pub fn new(stream: Stream, mask_type: MaskType) -> Self {
        Self {
            stream,
            mask_type,
            custom_bbox: None,
            group_color_space: GroupColorSpace::Rgb,
        }
    }
}

/// How a mask turns its content into transparency.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MaskType {
    /// The luminosity of the mask content is the alpha.
    Luminosity,
    /// The alpha of the mask content is the alpha.
    Alpha,
}

impl MaskType {
    fn name(self) -> Name<'static> {
        match self {
            Self::Alpha => Name(b"Alpha"),
            Self::Luminosity => Name(b"Luminosity"),
        }
    }
}

impl Cacheable for Mask {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let group = ser.register(XObject::new(
            self.stream,
            false,
            Some(self.group_color_space),
            self.custom_bbox,
        ));
        let mut dict = ser.chunk(Section::Masks).indirect(root).dict();
        dict.pair(Name(b"Type"), Name(b"Mask"));
        dict.pair(Name(b"S"), self.mask_type.name());
        dict.pair(Name(b"G"), group);
        dict.finish();
    }
}
