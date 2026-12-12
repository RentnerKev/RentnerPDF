//! Graphics: content that is drawn several times without repeating it in the file.

use crate::pdf::stream::Stream;
use crate::pdf::xobject::XObject;

/// A reusable piece of content. Drawing it again only costs a reference to its form XObject.
#[derive(PartialEq, Eq, Debug, Hash, Clone)]
pub struct Graphic {
    pub(crate) x_object: XObject,
}

impl Graphic {
    /// A graphic from a stream. If `isolated`, it is a transparency group that is composited
    /// separately from its backdrop.
    pub fn new(stream: Stream, isolated: bool) -> Self {
        Self {
            x_object: XObject::new(stream, isolated, None, None),
        }
    }
}
