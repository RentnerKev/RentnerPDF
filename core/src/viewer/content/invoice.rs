//! The XML of an electronic invoice that a PDF contains. The search is the
//! engine's (`crate::embedded_invoice`); the viewer gives it its own budget.

use crate::embedded_invoice::{self, InvoiceFile, Stop};
use crate::pdf::syntax::Meter;

use super::{Document, Error};

/// The bytes the search may read and decode.
const MAX_WORK: u64 = 64 * 1024 * 1024;

impl Document {
    /// Return the embedded XML of a Factur-X or ZUGFeRD invoice.
    ///
    /// A file with one of the standard names wins. Without one, this is the
    /// first XML file that looks like such an invoice.
    pub fn invoice(&self) -> Result<Option<InvoiceFile>, Error> {
        let mut meter = Meter::new(MAX_WORK);
        embedded_invoice::find(self.indexed.xref(), &self.parse, &mut meter, None).map_err(|stop| {
            match stop {
                Stop::Invalid => Error::InvalidPdf,
                Stop::Refused(_) | Stop::Aborted(_) => Error::Limit,
            }
        })
    }
}

/// The name with its length in front, then the XML. Nothing without a file.
#[cfg(all(target_arch = "wasm32", not(rentnerpdf_layout_viewer)))]
pub(in crate::viewer) fn encode(file: Option<InvoiceFile>) -> Vec<u8> {
    let Some(InvoiceFile { name, xml }) = file else {
        return Vec::new();
    };
    let mut output = Vec::with_capacity(4 + name.len() + xml.len());
    output.extend_from_slice(&(name.len() as u32).to_le_bytes());
    output.extend_from_slice(name.as_bytes());
    output.extend_from_slice(&xml);
    output
}
