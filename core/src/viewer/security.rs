//! Viewer-only password authentication. The reconstructed bytes stay inside
//! the renderer, distinct from the original file handed back to applications.

mod aes;
mod hash;
mod rewrite;
mod standard;

use std::sync::Arc;

use crate::pdf::syntax::{Index, LoadPdfError, Refusal, encrypted_xref_work};

use self::standard::Standard;
use super::{Error, MAX_FILE_BYTES, MAX_PAGE_WORK};

pub(super) fn decrypt(bytes: Vec<u8>, password: &str) -> Result<Vec<u8>, Error> {
    if bytes.len() > MAX_FILE_BYTES {
        return Err(Error::Limit);
    }
    encrypted_xref_work(&bytes, MAX_PAGE_WORK).map_err(|error| match error {
        Refusal::Budget | Refusal::Predictor => Error::Limit,
        _ => Error::InvalidPdf,
    })?;
    let source = Arc::new(bytes);
    let Some(indexed) =
        Index::read_encrypted(Arc::clone(&source)).map_err(|error| match error {
            LoadPdfError::Invalid => Error::InvalidPdf,
            LoadPdfError::Encrypted => Error::EncryptedPdf,
        })?
    else {
        return Arc::try_unwrap(source).map_err(|_| Error::InvalidPdf);
    };
    let standard = Standard::authenticate(
        &indexed.encryption,
        indexed.document_id.as_deref(),
        password,
    )?;
    rewrite::plaintext(indexed, &standard)
}
