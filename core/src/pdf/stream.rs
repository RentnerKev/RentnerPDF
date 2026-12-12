//! Drawing outside of a page: masks, tiling patterns, graphics and layers.
//!
//! A [`StreamBuilder`] (from `Surface::stream_builder`) opens a surface that is independent of
//! the surface it was created from. Its content becomes a [`Stream`], which `Mask`, `Pattern`
//! and `Graphic` take.
//!
//! A stream that a layer of a tagged page draws into has a content tag number and counts its
//! marked-content sequences, so that the form XObject it becomes can register its entry of the
//! parent tree when it is serialized.

use std::borrow::Cow;

use crate::deflate::encode_zlib;
use crate::geometry::Rect;
use crate::geometry::matrix::{Bounds, Matrix};
use crate::pdf::configure::ValidationError;
use crate::pdf::content::ContentBuilder;
use crate::pdf::resource::ResourceDictionary;
use crate::pdf::serialize::{SerializeSettings, Serializer};
use crate::pdf::surface::Surface;
use crate::pdf::writer::{Dict, Name};

/// Encoded drawing instructions together with the resources they use.
#[derive(Debug, Hash, Eq, PartialEq, Clone)]
pub struct Stream {
    pub(crate) content: Vec<u8>,
    pub(crate) bbox: Bounds,
    // Whoever uses a stream must pass its errors on to the serializer.
    pub(crate) validation_errors: Vec<ValidationError>,
    pub(crate) resources: ResourceDictionary,
    pub(crate) uses_mask: bool,
    /// The number of marked-content sequences with an id.
    pub(crate) mcids: u32,
    /// The number of the content tag of the stream, which makes the tagged content of a layer
    /// distinct from equal content elsewhere.
    pub(crate) xobject_tag: Option<u32>,
}

impl Stream {
    pub(crate) fn empty() -> Self {
        Self {
            content: Vec::new(),
            bbox: Bounds::EMPTY,
            validation_errors: Vec::new(),
            resources: ResourceDictionary::default(),
            uses_mask: false,
            mcids: 0,
            xobject_tag: None,
        }
    }
}

/// Creates a [`Stream`] by drawing on a surface.
pub struct StreamBuilder<'a> {
    ser: &'a mut Serializer,
    stream: Stream,
    base_transform: Matrix,
}

impl<'a> StreamBuilder<'a> {
    pub(crate) fn new(ser: &'a mut Serializer, base_transform: Matrix) -> Self {
        Self {
            ser,
            stream: Stream::empty(),
            base_transform,
        }
    }

    /// A surface with the y axis pointing down whose bounding box is computed from what is
    /// drawn on it.
    pub fn surface(&mut self) -> Surface<'_> {
        let content = ContentBuilder::new(Matrix::IDENTITY, true, self.ser);
        self.surface_with(content)
    }

    /// A surface for a stream with the given bounding box, which is used as is.
    pub fn surface_with_bbox(&mut self, bbox: Rect) -> Surface<'_> {
        let height = bbox.height() as f32;
        let root = Matrix::from_row(1.0, 0.0, 0.0, -1.0, 0.0, height);
        let mut content = ContentBuilder::new(root, false, self.ser);
        if let Some(bounds) = Bounds::from_rect(bbox) {
            content.expand_bbox(bounds);
        }
        self.surface_with(content)
    }

    fn surface_with(&mut self, content: ContentBuilder) -> Surface<'_> {
        let stream = &mut self.stream;
        let finish = Box::new(move |finished: Stream, _| *stream = finished);
        Surface::new(self.ser, content, self.base_transform, None, finish)
    }

    /// The finished stream.
    pub fn finish(self) -> Stream {
        self.stream
    }
}

/// The filters of a stream and the bytes after they were applied.
pub(crate) struct FilterStream<'a> {
    content: Cow<'a, [u8]>,
    filters: Vec<Filter>,
}

#[derive(Clone, Copy)]
enum Filter {
    Flate,
    FlatePng {
        colors: i32,
        bits_per_component: i32,
        columns: i32,
    },
    Dct {
        without_color_transform: bool,
    },
    AsciiHex,
}

impl Filter {
    fn name(self) -> &'static [u8] {
        match self {
            Self::Flate | Self::FlatePng { .. } => b"FlateDecode",
            Self::Dct { .. } => b"DCTDecode",
            Self::AsciiHex => b"ASCIIHexDecode",
        }
    }

    fn is_binary(self) -> bool {
        !matches!(self, Self::AsciiHex)
    }

    fn has_params(self) -> bool {
        match self {
            Self::FlatePng { .. } => true,
            Self::Dct {
                without_color_transform,
            } => without_color_transform,
            Self::Flate | Self::AsciiHex => false,
        }
    }

    fn write_params(self, mut dict: Dict<'_>) {
        match self {
            Self::Dct { .. } => {
                dict.pair(Name(b"ColorTransform"), 0);
            }
            Self::FlatePng {
                colors,
                bits_per_component,
                columns,
            } => {
                dict.pair(Name(b"Predictor"), 15);
                dict.pair(Name(b"Colors"), colors);
                dict.pair(Name(b"BitsPerComponent"), bits_per_component);
                dict.pair(Name(b"Columns"), columns);
            }
            Self::Flate | Self::AsciiHex => {}
        }
    }
}

impl<'a> FilterStream<'a> {
    fn plain(content: &'a [u8]) -> Self {
        Self {
            content: Cow::Borrowed(content),
            filters: Vec::new(),
        }
    }

    /// The bytes to write as the stream data.
    pub(crate) fn data(&self) -> &[u8] {
        &self.content
    }

    /// Writes `/Filter` and `/DecodeParms`. The filters are listed in the order a reader
    /// applies them, which is the reverse of the order they were applied in.
    pub(crate) fn write_filters(&self, dict: &mut Dict<'_>) {
        match self.filters.as_slice() {
            [] => {}
            [filter] => {
                dict.pair(Name(b"Filter"), Name(filter.name()));
                if filter.has_params() {
                    filter.write_params(dict.insert(Name(b"DecodeParms")).dict());
                }
            }
            filters => {
                dict.insert(Name(b"Filter"))
                    .array()
                    .items(filters.iter().rev().map(|filter| Name(filter.name())));
                if filters.iter().any(|filter| filter.has_params()) {
                    let mut params = dict.insert(Name(b"DecodeParms")).array();
                    for filter in filters.iter().rev() {
                        if filter.has_params() {
                            filter.write_params(params.push().dict());
                        } else {
                            params.push().primitive(crate::pdf::writer::Null);
                        }
                    }
                }
            }
        }
    }

    fn apply(&mut self, filter: Filter) {
        let encoded = match filter {
            Filter::Flate | Filter::FlatePng { .. } => encode_zlib(&self.content),
            Filter::AsciiHex => hex_encode(&self.content),
            Filter::Dct { .. } => return,
        };
        self.content = Cow::Owned(encoded);
        self.filters.push(filter);
    }

    /// Hex-encodes binary data if the document must be ASCII-compatible.
    fn finish(mut self, settings: &SerializeSettings, binary_input: bool) -> Self {
        let binary = match self.filters.last() {
            Some(filter) => filter.is_binary(),
            None => false,
        };
        if settings.ascii_compatible
            && !self.content.is_empty()
            && (binary || (binary_input && self.content.iter().any(|byte| !byte.is_ascii())))
        {
            self.apply(Filter::AsciiHex);
        }
        self
    }
}

fn hex_encode(data: &[u8]) -> Vec<u8> {
    const COLUMNS: usize = 35;
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    let mut output = Vec::with_capacity(2 * data.len() + data.len() / COLUMNS);
    for (index, byte) in data.iter().enumerate() {
        output.push(DIGITS[usize::from(byte >> 4)]);
        output.push(DIGITS[usize::from(byte & 15)]);
        if index % COLUMNS == COLUMNS - 1 {
            output.push(b'\n');
        }
    }
    output
}

impl Serializer {
    /// A content stream, compressed if the settings ask for it.
    pub(crate) fn filter_stream_content<'a>(&self, content: &'a [u8]) -> FilterStream<'a> {
        let mut stream = FilterStream::plain(content);
        if self.settings.compress_content_streams {
            stream.apply(Filter::Flate);
        }
        stream.finish(&self.settings, false)
    }

    /// Data that is already zlib-compressed.
    pub(crate) fn filter_stream_deflated<'a>(&self, content: &'a [u8]) -> FilterStream<'a> {
        let mut stream = FilterStream::plain(content);
        stream.filters.push(Filter::Flate);
        stream.finish(&self.settings, false)
    }

    /// PNG image data: zlib with the PNG predictors.
    pub(crate) fn filter_stream_png<'a>(
        &self,
        content: &'a [u8],
        colors: i32,
        bits_per_component: i32,
        columns: i32,
    ) -> FilterStream<'a> {
        let mut stream = FilterStream::plain(content);
        stream.filters.push(Filter::FlatePng {
            colors,
            bits_per_component,
            columns,
        });
        stream.finish(&self.settings, false)
    }

    /// JPEG data, which is DCT-encoded already.
    pub(crate) fn filter_stream_jpeg<'a>(
        &self,
        content: &'a [u8],
        without_color_transform: bool,
    ) -> FilterStream<'a> {
        let mut stream = FilterStream::plain(content);
        stream.filters.push(Filter::Dct {
            without_color_transform,
        });
        stream.finish(&self.settings, false)
    }

    /// Binary data that the document compresses itself.
    pub(crate) fn filter_stream_binary<'a>(&self, content: &'a [u8]) -> FilterStream<'a> {
        let mut stream = FilterStream::plain(content);
        stream.apply(Filter::Flate);
        stream.finish(&self.settings, true)
    }

    /// Binary data that is stored as is.
    pub(crate) fn filter_stream_uncompressed<'a>(&self, content: &'a [u8]) -> FilterStream<'a> {
        FilterStream::plain(content).finish_binary(&self.settings)
    }

    /// Content that is stored as is when compression would not shrink it by a quarter.
    pub(crate) fn filter_stream_auto<'a>(&self, content: &'a [u8]) -> FilterStream<'a> {
        let mut compressed = FilterStream::plain(content);
        compressed.apply(Filter::Flate);
        const MAX_COMPRESSED_PERCENT: usize = 75;
        if content.is_empty()
            || 100 * compressed.content.len() / content.len() > MAX_COMPRESSED_PERCENT
        {
            FilterStream::plain(content).finish_binary(&self.settings)
        } else {
            compressed.finish_binary(&self.settings)
        }
    }
}

impl<'a> FilterStream<'a> {
    fn finish_binary(self, settings: &SerializeSettings) -> Self {
        self.finish(settings, true)
    }
}
