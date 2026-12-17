//! Hand-built source documents for the page export tests.

use crate::common::pdf::{flate_stream, pdf_of, stream};

/// A document whose pages have their own size, text and color. Object 1 is
/// the catalog, 2 the page tree and 3 a font. A page and its content follow
/// for each page: page `n` is object `4 + 2 * n`.
pub struct Source {
    catalog: String,
    /// Entries of every page besides its tree, font and content.
    pages: Vec<String>,
    /// More objects; the first one follows the pages.
    objects: Vec<Vec<u8>>,
    content: Option<&'static str>,
    compressed: bool,
}

impl Source {
    pub fn new(pages: &[&str]) -> Self {
        Self {
            catalog: String::new(),
            pages: pages.iter().map(|page| (*page).to_owned()).collect(),
            objects: Vec::new(),
            content: None,
            compressed: true,
        }
    }

    /// `count` pages of 200 by 100 points.
    pub fn plain(count: usize) -> Self {
        Self::new(&vec!["/MediaBox[0 0 200 100]"; count])
    }

    /// One page with colored boxes on whole pixels and no text.
    pub fn boxes() -> Self {
        Self {
            content: Some("1 0 0 rg 10 10 40 20 re f 0 0 1 rg 150 60 30 35 re f"),
            ..Self::plain(1)
        }
    }

    /// Writes the content as plain bytes, so the file is text.
    pub fn uncompressed(mut self) -> Self {
        self.compressed = false;
        self
    }

    /// Adds entries to the catalog.
    pub fn catalog(mut self, entries: &str) -> Self {
        self.catalog.push_str(entries);
        self
    }

    /// Adds entries to a page.
    pub fn page(mut self, index: usize, entries: &str) -> Self {
        self.pages[index].push_str(entries);
        self
    }

    pub fn object(mut self, object: impl AsRef<[u8]>) -> Self {
        self.objects.push(object.as_ref().to_vec());
        self
    }

    pub fn build(&self) -> Vec<u8> {
        let kids: String = (0..self.pages.len())
            .map(|page| format!("{} 0 R ", 4 + 2 * page))
            .collect();
        let mut objects = vec![
            format!("<</Type/Catalog/Pages 2 0 R{}>>", self.catalog).into_bytes(),
            format!("<</Type/Pages/Kids[{kids}]/Count {}>>", self.pages.len()).into_bytes(),
            b"<</Type/Font/Subtype/Type1/BaseFont/Helvetica/Encoding/WinAnsiEncoding>>".to_vec(),
        ];
        for (index, page) in self.pages.iter().enumerate() {
            let text = format!(
                "0.{index} 0.5 0.9 rg 10 10 40 20 re f \
                 0 g BT /F1 12 Tf 60 40 Td (Page {index}) Tj ET"
            );
            let content = self.content.unwrap_or(&text).as_bytes();
            // A page of the test can bring its own resources and content.
            let mut entries = String::new();
            if !page.contains("/Resources") {
                entries.push_str("/Resources<</Font<</F1 3 0 R>>>>");
            }
            if !page.contains("/Contents") {
                entries.push_str(&format!("/Contents {} 0 R", 5 + 2 * index));
            }
            objects.push(format!("<</Type/Page/Parent 2 0 R{entries}{page}>>").into_bytes());
            objects.push(if self.compressed {
                flate_stream("", content)
            } else {
                stream("", content)
            });
        }
        objects.extend(self.objects.iter().cloned());
        pdf_of(&objects)
    }
}

/// A form over three pages. The group holds the text fields `name` with a
/// widget on the pages 0 and 2, and `note` on page 1. A radio group has a
/// button on every page, and page 0 a signed and an unsigned signature field.
/// Everything that belongs to page 1 alone is called secret.
pub fn form() -> Vec<u8> {
    let appearance = stream(
        "/Subtype/Form/BBox[0 0 60 20]/Resources<</Font<</F1 3 0 R>>>>",
        b"/Tx BMC BT /F1 9 Tf 2 5 Td (Sample value) Tj ET EMC",
    );
    Source::plain(3)
        .catalog("/AcroForm<</Fields[10 0 R 17 0 R 21 0 R 22 0 R]/CO[15 0 R 12 0 R]")
        .catalog("/DA(/F1 9 Tf 0 g)/DR<</Font<</F1 3 0 R>>>>/NeedAppearances true")
        .catalog("/SigFlags 3/XFA(secret xfa)>>")
        .page(0, "/Annots[13 0 R 18 0 R 21 0 R 22 0 R]")
        .page(1, "/Annots[15 0 R 19 0 R]")
        .page(2, "/Annots[14 0 R 20 0 R]")
        // 10: the group with what its fields inherit. 11: a field without widgets.
        .object("<</T(group)/FT/Tx/DA(/F1 11 Tf 0 g)/Kids[11 0 R 12 0 R 15 0 R]>>")
        .object("<</T(empty)/Parent 10 0 R/V(secret empty)>>")
        // 12: the field `name`, then its widgets and 15: the field `note`.
        .object("<</T(name)/Parent 10 0 R/V(Sample value)/Kids[13 0 R 14 0 R]>>")
        .object("<</Subtype/Widget/Parent 12 0 R/Rect[10 60 70 80]/AP<</N 16 0 R>>>>")
        .object("<</Subtype/Widget/Parent 12 0 R/Rect[20 60 80 80]/AP<</N 16 0 R>>>>")
        .object("<</Subtype/Widget/T(note)/Parent 10 0 R/V(secret note)/Rect[0 0 9 9]>>")
        .object(appearance)
        // 17: the radio group with its buttons.
        .object("<</T(choice)/FT/Btn/Ff 49152/V/b/Kids[18 0 R 19 0 R 20 0 R]>>")
        .object("<</Subtype/Widget/Parent 17 0 R/Rect[0 0 9 9]/AS/Off/AP<</N<</a 16 0 R>>>>>>")
        .object("<</Subtype/Widget/Parent 17 0 R/Rect[0 0 9 9]/AS/b/AP<</N<</b 16 0 R>>>>>>")
        .object("<</Subtype/Widget/Parent 17 0 R/Rect[0 0 9 9]/AS/Off/AP<</N<</c 16 0 R>>>>>>")
        // 21 and 22: the signature fields.
        .object(
            "<</Subtype/Widget/FT/Sig/T(signed)/F 4/Rect[100 10 160 30]/AP<</N 16 0 R>>\
             /V<</Type/Sig/Filter/Adobe.PPKLite/ByteRange[0 1 2 3]/Contents<DEADBEEF>>>>>",
        )
        .object("<</Subtype/Widget/FT/Sig/T(unsigned)/F 4/Rect[100 40 160 60]>>")
        .build()
}

/// Names object `id` as the document information of a built PDF.
pub fn with_info(pdf: &[u8], id: usize) -> Vec<u8> {
    let root = b"/Root 1 0 R";
    let at = pdf
        .windows(root.len())
        .rposition(|window| window == root)
        .expect("trailer");
    let (head, tail) = pdf.split_at(at);
    [head, format!("/Info {id} 0 R").as_bytes(), tail].concat()
}
