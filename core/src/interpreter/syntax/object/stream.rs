//! Streams.

use crate::interpreter::syntax::filter::Filter;
use crate::interpreter::syntax::object::Dict;
use crate::interpreter::syntax::object::Name;
use crate::interpreter::syntax::object::dict::keys::{DECODE_PARMS, DP, F, FILTER, LENGTH};
use crate::interpreter::syntax::object::{Array, ObjectIdentifier};
use crate::interpreter::syntax::object::{Object, ObjectLike, ObjectRefLike};
use crate::interpreter::syntax::reader::Reader;
use crate::interpreter::syntax::reader::{Readable, ReaderContext, ReaderExt, Skippable};
use core::fmt::{Debug, Display, Formatter};
use std::borrow::Cow;

struct FiltersAndParams<'a> {
    filters: Vec<Filter>,
    params: Vec<Dict<'a>>,
}

/// A stream of arbitrary data.
#[derive(Clone)]
pub struct Stream<'a> {
    dict: Dict<'a>,
    data: &'a [u8],
}

impl PartialEq for Stream<'_> {
    fn eq(&self, other: &Self) -> bool {
        self.dict == other.dict && self.data == other.data
    }
}

/// Additional parameters for decoding images.
#[derive(Clone, PartialEq, Default)]
pub struct ImageDecodeParams {
    /// Whether the color space of the image is an indexed color space.
    pub is_indexed: bool,
    /// The bits per component of the image, if that information is available.
    pub bpc: Option<u8>,
    /// The components per channel of the image, if that information is available.
    pub num_components: Option<u8>,
    /// A target resolution for the image. Note that this is only a hint so that
    /// in case it's possible, a version of the image will be extracted that
    /// is as close as possible to the hinted dimension.
    pub target_dimension: Option<(u32, u32)>,
    /// The width of the image as indicated by the image dictionary.
    pub width: u32,
    /// The height of the image as indicated by the image dictionary.
    pub height: u32,
}

impl<'a> Stream<'a> {
    pub(crate) fn new(data: &'a [u8], dict: Dict<'a>) -> Self {
        Self { dict, data }
    }

    fn filters_and_params(&self) -> FiltersAndParams<'a> {
        let mut collected_filters = Vec::new();
        let mut collected_params = Vec::new();

        if let Some(filter) = self
            .dict
            .get::<Name<'_>>(F)
            .or_else(|| self.dict.get::<Name<'_>>(FILTER))
            .and_then(Filter::from_name)
        {
            let params = self
                .dict
                .get::<Dict<'_>>(DP)
                .or_else(|| self.dict.get::<Dict<'_>>(DECODE_PARMS))
                .unwrap_or_default();

            collected_filters.push(filter);
            collected_params.push(params);
        } else if let Some(filters) = self
            .dict
            .get::<Array<'_>>(F)
            .or_else(|| self.dict.get::<Array<'_>>(FILTER))
        {
            let filters = filters.iter::<Name<'_>>().map(Filter::from_name);
            let mut params = self
                .dict
                .get::<Array<'_>>(DP)
                .or_else(|| self.dict.get::<Array<'_>>(DECODE_PARMS))
                .map(|a| a.iter::<Object<'_>>());

            for filter in filters {
                let params = params
                    .as_mut()
                    .and_then(|p| p.next())
                    .and_then(|p| p.into_dict())
                    .unwrap_or_default();

                if let Some(filter) = filter {
                    collected_filters.push(filter);
                    collected_params.push(params);
                }
            }
        }

        FiltersAndParams {
            filters: collected_filters,
            params: collected_params,
        }
    }

    /// Return the raw data of the stream, before applying its filters.
    pub fn raw_data(&self) -> Cow<'a, [u8]> {
        Cow::Borrowed(self.data)
    }

    /// Return the raw, underlying dictionary of the stream.
    pub fn dict(&self) -> &Dict<'a> {
        &self.dict
    }

    /// Return the object identifier of the stream.
    pub fn obj_id(&self) -> ObjectIdentifier {
        self.dict.obj_id().unwrap_or_else(|| {
            // In theory shouldn't ever happen, but could theoretically be
            // triggered in a crafted PDF.
            ObjectIdentifier::new(0, 0)
        })
    }

    /// Return the filters that are applied to the stream.
    pub fn filters(&self) -> Vec<Filter> {
        self.filters_and_params().filters
    }

    /// Return the decoded data of the stream.
    ///
    /// Note that the result of this method will not be cached, so calling it multiple
    /// times is expensive.
    pub fn decoded(&self) -> Result<Cow<'a, [u8]>, DecodeFailure> {
        self.decoded_image(&ImageDecodeParams::default())
            .map(|r| r.data)
    }

    /// Return the decoded data of a stream that isn't an image.
    ///
    /// Fails with [`DecodeFailure::ImageDecode`] if the stream uses an image filter
    /// (`DCTDecode`, `JPXDecode`, `JBIG2Decode` or `CCITTFaxDecode`). Use
    /// [`Stream::decoded_image`] for those.
    pub fn decoded_data(&self) -> Result<Cow<'a, [u8]>, DecodeFailure> {
        // Read the filters once for the check and the decoding.
        let filters_and_params = self.filters_and_params();

        if filters_and_params.filters.iter().any(|filter| {
            matches!(
                filter,
                Filter::DctDecode
                    | Filter::JpxDecode
                    | Filter::Jbig2Decode
                    | Filter::CcittFaxDecode
            )
        }) {
            return Err(DecodeFailure::ImageDecode);
        }

        self.decode_with(&filters_and_params, &ImageDecodeParams::default())
            .map(|r| r.data)
    }

    /// Return the decoded data of the stream, and return image metadata
    /// if available.
    pub fn decoded_image(
        &self,
        image_params: &ImageDecodeParams,
    ) -> Result<FilterResult<'a>, DecodeFailure> {
        self.decode_with(&self.filters_and_params(), image_params)
    }

    fn decode_with(
        &self,
        filters_and_params: &FiltersAndParams<'a>,
        image_params: &ImageDecodeParams,
    ) -> Result<FilterResult<'a>, DecodeFailure> {
        if matches!(
            self.dict.get::<Object<'_>>(F),
            Some(Object::String(_) | Object::Dict(_))
        ) {
            return Err(DecodeFailure::StreamDecode);
        }

        let data = self.raw_data();

        let mut current: Option<FilterResult<'a>> = None;

        for (i, (filter, params)) in filters_and_params
            .filters
            .iter()
            .zip(filters_and_params.params.iter())
            .enumerate()
        {
            if i == 0 && *filter == Filter::Crypt {
                continue;
            }

            let new = filter.apply(
                current.as_ref().map(|c| c.data.as_ref()).unwrap_or(&data),
                params,
                image_params,
            )?;
            current = Some(new);
        }

        Ok(current.unwrap_or(FilterResult {
            data,
            image_data: None,
        }))
    }
}

impl Debug for Stream<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(f, "Stream (len: {:?})", self.data.len())
    }
}

impl Display for Stream<'_> {
    fn fmt(&self, f: &mut Formatter<'_>) -> core::fmt::Result {
        write!(f, "Stream (len: {})", self.data.len())
    }
}

impl Skippable for Stream<'_> {
    fn skip(_: &mut Reader<'_>, _: bool) -> Option<()> {
        // A stream can never appear in a dict/array, so it should never be skipped.

        None
    }
}

impl<'a> Readable<'a> for Stream<'a> {
    fn read(r: &mut Reader<'a>, ctx: &ReaderContext<'a>) -> Option<Self> {
        let dict = r.read_with_context::<Dict<'_>>(ctx)?;
        r.skip_white_spaces_and_comments();
        r.forward_tag(b"stream")?;
        r.forward_tag(b"\n")
            .or_else(|| r.forward_tag(b"\r\n"))
            // Technically not allowed, but no reason to not try it.
            .or_else(|| r.forward_tag(b"\r"))?;

        let start = r.offset();
        let length = dict.get::<u32>(LENGTH).map(|length| length as usize);
        let end = ctx.xref().stream_end(r.data, start, length)?;
        let data = r.range(start..end.data)?;
        r.jump(end.after);

        Some(Self::new(data, dict))
    }
}

#[derive(Debug, Copy, Clone)]
/// A failure that can occur during decoding a data stream.
pub enum DecodeFailure {
    /// An image stream failed to decode.
    ImageDecode,
    /// A data stream failed to decode.
    StreamDecode,
    /// An unknown failure occurred.
    Unknown,
}

/// An image color space.
#[derive(Debug, Copy, Clone)]
pub enum ImageColorSpace {
    /// Grayscale color space.
    Gray,
    /// RGB color space.
    Rgb,
    /// CMYK color space.
    Cmyk,
    /// An unknown color space.
    Unknown(u8),
}

/// Additional data that is extracted from some image streams.
pub struct ImageData {
    /// An optional alpha channel of the image.
    pub alpha: Option<Vec<u8>>,
    /// The color space of the image.
    pub color_space: Option<ImageColorSpace>,
    /// The bits per component of the image.
    pub bits_per_component: u8,
    /// The width of the image.
    pub width: u32,
    /// The height of the image.
    pub height: u32,
}

/// The result of applying a filter.
pub struct FilterResult<'a> {
    /// The decoded data.
    pub data: Cow<'a, [u8]>,
    /// Additional data that is extracted from JPX image streams.
    pub image_data: Option<ImageData>,
}

impl FilterResult<'_> {
    pub(crate) fn from_data(data: Vec<u8>) -> Self {
        Self {
            data: Cow::Owned(data),
            image_data: None,
        }
    }
}

impl<'a> TryFrom<Object<'a>> for Stream<'a> {
    type Error = ();

    fn try_from(value: Object<'a>) -> Result<Self, Self::Error> {
        match value {
            Object::Stream(s) => Ok(s),
            _ => Err(()),
        }
    }
}

impl<'a> ObjectLike<'a> for Stream<'a> {}
impl<'a> ObjectRefLike<'a> for Stream<'a> {
    fn cast_ref<'b>(obj: &'b Object<'a>) -> Option<&'b Self> {
        match obj {
            Object::Stream(stream) => Some(stream),
            _ => None,
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use crate::interpreter::syntax::object::{ObjectIdentifier, Stream};
    use crate::interpreter::syntax::pdf::Pdf;
    use crate::interpreter::syntax::reader::Reader;
    use crate::interpreter::syntax::reader::{ReaderContext, ReaderExt};

    #[test]
    fn display() {
        let mut reader = Reader::new(b"<< /Length 3 >> stream\nabc\nendstream");
        let stream = reader
            .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .unwrap();

        assert_eq!(format!("{stream}"), "Stream (len: 3)");
    }

    #[test]
    fn stream() {
        let data = b"<< /Length 10 >> stream\nabcdefghij\nendstream";
        let mut r = Reader::new(data);
        let stream = r
            .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .unwrap();

        assert_eq!(stream.data, b"abcdefghij");
    }

    #[test]
    fn stream_fallback() {
        let data = b"<< /Length 999 >> stream\nabcdefghij\nendstream";
        let mut r = Reader::new(data);
        let stream = r
            .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .unwrap();

        assert_eq!(stream.data, b"abcdefghij");
    }

    #[test]
    fn stream_fallback_leaves_out_white_space() {
        for data in [
            &b"<< >> stream\r\n ab \n\0 endstream"[..],
            b"<< /Length 2 >> stream\n ab x endstream endstream",
            b"<< /Length -1 >> stream\r ab\nendstream",
        ] {
            let mut r = Reader::new(data);
            let stream = r
                .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
                .unwrap();
            assert!(matches!(stream.data, b" ab" | b" ab x"), "{stream:?}");
        }
        let mut r = Reader::new(b"<< /Length 2 >> stream\nab endstrea");
        assert!(
            r.read_with_context::<Stream<'_>>(&ReaderContext::dummy())
                .is_none()
        );
        assert_eq!(r.offset(), 0);
    }

    #[test]
    fn damaged_streams_are_searched_once() {
        const STREAMS: u32 = 2000;
        for tail in ["", "\nendstream\n"] {
            let mut data = "%PDF-1.7\n1 0 obj\n<< /Type /Catalog /Pages 2 0 R >>\nendobj\n\
                            2 0 obj\n<< /Type /Pages /Kids [] /Count 0 >>\nendobj\n"
                .to_owned();
            let mut table = format!("xref\n3 {STREAMS}\n");
            for id in 3..3 + STREAMS {
                table.push_str(&format!("{:010} 00000 n \n", data.len()));
                data.push_str(&format!(
                    "{id} 0 obj\n<< /Length 9 >>\nstream\n{id}\nendobj\n"
                ));
            }
            data.push_str(tail);
            let (start, pages) = (data.len(), data.find("2 0 obj").unwrap());
            data.push_str(&format!(
                "{table}1 2\n{:010} 00000 n \n{pages:010} 00000 n \n\
                 trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{start}\n%%EOF\n",
                data.find("1 0 obj").unwrap(),
                3 + STREAMS,
            ));
            let length = data.len();
            let pdf = Pdf::new(data.into_bytes()).unwrap();
            // Drawing reads a stream again for every use.
            for _ in 0..3 {
                for id in 3..3 + STREAMS {
                    let stream = pdf.xref().get::<Stream<'_>>(ObjectIdentifier::new(id, 0));
                    assert_eq!(stream.is_some(), !tail.is_empty());
                    if let Some(stream) = stream {
                        assert!(stream.data.starts_with(format!("{id}\nendobj").as_bytes()));
                        assert!(stream.data.ends_with(b"\nendobj"));
                    }
                }
            }
            let index = pdf.xref().imported().unwrap().xref();
            let searched = index.file(index.source()).unwrap().searched();
            assert!(searched <= length + 10, "{searched} of {length} bytes");
        }
    }

    #[test]
    fn stream_with_external_file() {
        let data = b"<< /Length 3 /F (data.bin) >> stream\nabc\nendstream";
        let mut r = Reader::new(data);
        let stream = r
            .read_with_context::<Stream<'_>>(&ReaderContext::dummy())
            .unwrap();

        assert_eq!(stream.data, b"abc");
        assert!(
            stream
                .dict()
                .contains_key(crate::interpreter::syntax::object::dict::keys::F)
        );
        assert!(stream.decoded().is_err());
    }

    #[test]
    fn inline_filter_abbreviation_still_decodes() {
        let mut r = Reader::new(b"<< /F /AHx >>");
        let dict = r
            .read_with_context::<crate::interpreter::syntax::object::Dict<'_>>(
                &ReaderContext::dummy(),
            )
            .unwrap();
        let stream = Stream::new(b"41>", dict);

        assert_eq!(stream.decoded().unwrap().as_ref(), b"A");
    }
}
