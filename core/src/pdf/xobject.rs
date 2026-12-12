//! Form XObjects: streams that are drawn as a unit, optionally as a transparency group.

use std::sync::Arc;

use crate::geometry::matrix::Bounds;
use crate::hash::Prehashed;
use crate::pdf::color::{luma, rgb};
use crate::pdf::configure::ValidationError;
use crate::pdf::serialize::{Cacheable, Section, Serializer};
use crate::pdf::stream::Stream;
use crate::pdf::writer::{Finish, Name, Ref};

/// The colour space of a transparency group.
#[derive(Debug, Hash, Eq, PartialEq, Clone, Copy)]
pub(crate) enum GroupColorSpace {
    Rgb,
    Luma,
}

#[derive(Debug, Hash, Eq, PartialEq)]
struct Repr {
    stream: Stream,
    isolated: bool,
    group_color_space: Option<GroupColorSpace>,
    custom_bbox: Option<Bounds>,
}

#[derive(Debug, Hash, Clone, Eq, PartialEq)]
pub(crate) struct XObject(Arc<Prehashed<Repr>>);

impl XObject {
    pub(crate) fn new(
        stream: Stream,
        isolated: bool,
        mut group_color_space: Option<GroupColorSpace>,
        custom_bbox: Option<Bounds>,
    ) -> Self {
        // A soft mask in the stream always makes a transparency group. Apple Preview applies
        // the transform of an XObject with a soft mask but without a group twice to the mask.
        if stream.uses_mask {
            group_color_space.get_or_insert(GroupColorSpace::Rgb);
        }
        Self(Arc::new(Prehashed::new(Repr {
            stream,
            isolated,
            group_color_space,
            custom_bbox,
        })))
    }

    pub(crate) fn bbox(&self) -> Bounds {
        self.0.custom_bbox.unwrap_or(self.0.stream.bbox)
    }
}

impl Cacheable for XObject {
    fn serialize(self, ser: &mut Serializer, root: Ref) {
        let stream = &self.0.stream;
        for error in &stream.validation_errors {
            ser.register_validation_error(error.clone());
        }
        let use_group = self.0.isolated || self.0.group_color_space.is_some();
        if use_group {
            let location = ser.location;
            ser.register_validation_error(ValidationError::Transparency(location));
        }
        let struct_parent = stream
            .xobject_tag
            .and_then(|tag| ser.register_xobject_struct_parent(tag, stream.mcids, root));

        // The colour space is optional for nested groups, but required for one without a
        // parent group or page, so it is always written.
        let group_space = use_group.then(|| {
            let no_device_cs = ser.settings.no_device_cs;
            let space = match self.0.group_color_space.unwrap_or(GroupColorSpace::Rgb) {
                GroupColorSpace::Rgb => rgb::color_space(no_device_cs),
                GroupColorSpace::Luma => luma::color_space(no_device_cs),
            };
            ser.register_color_space(space)
        });

        let mut chunk = ser.new_chunk();
        let filtered = ser.filter_stream_content(&stream.content);
        let mut form = chunk.form_xobject(root, filtered.data());
        filtered.write_filters(&mut form);
        stream.resources.write_to(&mut form, ser);
        form.bbox(self.bbox().pdf_rect());
        if let Some(parent) = struct_parent {
            form.struct_parents(parent);
        }
        if use_group {
            let mut group = form.group();
            group.transparency();
            if self.0.isolated {
                group.isolated(true);
            }
            if let Some(space) = group_space {
                space.write(group.insert(Name(b"CS")));
            }
            group.finish();
        }
        form.finish();
        ser.chunk(Section::XObjects).extend(&chunk);
    }
}
