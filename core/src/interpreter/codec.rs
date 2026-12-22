//! Image codecs behind the PDF stream filters of [`crate::interpreter::syntax`].
//!
//! They are adapted from the Hayro decoder crates (Apache-2.0 OR MIT, Copyright (c) The
//! Hayro Authors) and tailored to what the filters need: std only, scalar code paths and
//! lenient decoding without cancellation.
//!
//! - [`ccitt`]: CCITT Group 3 and Group 4 fax data (`CCITTFaxDecode`), from `hayro-ccitt`.
//! - [`jbig2`]: JBIG2 pages embedded in PDF streams (`JBIG2Decode`), from `hayro-jbig2`.
//! - [`jpx`]: JPEG 2000 images and codestreams (`JPXDecode`), from `hayro-jpeg2000`.
//! - [`mq`]: the MQ arithmetic decoder that JBIG2 and JPEG 2000 share.

pub(crate) mod ccitt;
#[cfg(not(rentnerpdf_host_images))]
pub(crate) mod jbig2;
#[cfg(not(rentnerpdf_host_images))]
pub(crate) mod jpx;
#[cfg(not(rentnerpdf_host_images))]
mod mq;

#[cfg(test)]
mod differential_tests;
