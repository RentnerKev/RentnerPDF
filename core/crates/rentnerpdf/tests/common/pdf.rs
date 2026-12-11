//! Hand-built PDFs for the letterhead tests: numbered objects, stream
//! objects and a correct cross-reference table.

/// A PDF of the given objects (object 1 first) with a correct
/// cross-reference table.
pub fn pdf_of(objects: &[impl AsRef<[u8]>]) -> Vec<u8> {
    let mut pdf = b"%PDF-1.7\n".to_vec();
    let mut offsets = Vec::new();
    for (index, object) in objects.iter().enumerate() {
        offsets.push(write_object(&mut pdf, index + 1, object.as_ref()));
    }
    let xref = pdf.len();
    pdf.extend_from_slice(
        format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
    );
    for offset in offsets {
        pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
    }
    pdf.extend_from_slice(
        format!(
            "trailer\n<</Size {}/Root 1 0 R>>\nstartxref\n{xref}\n%%EOF\n",
            objects.len() + 1
        )
        .as_bytes(),
    );
    pdf
}

/// Appends object `number` to `pdf` and returns its offset.
pub fn write_object(pdf: &mut Vec<u8>, number: usize, object: &[u8]) -> usize {
    let offset = pdf.len();
    pdf.extend_from_slice(format!("{number} 0 obj\n").as_bytes());
    pdf.extend_from_slice(object);
    pdf.extend_from_slice(b"\nendobj\n");
    offset
}

/// A stream object of `data` as is; `dictionary` holds the entries besides
/// `/Length`.
pub fn stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let mut object = format!("<<{dictionary}/Length {}>>\nstream\n", data.len()).into_bytes();
    object.extend_from_slice(data);
    object.extend_from_slice(b"\nendstream");
    object
}

/// A stream object of `data` compressed with FlateDecode; `dictionary`
/// holds the entries besides `/Filter` and `/Length`.
pub fn flate_stream(dictionary: &str, data: &[u8]) -> Vec<u8> {
    let data = rentnerpdf_pdf::deflate::encode_zlib(data);
    let mut stream = format!(
        "<< {dictionary} /Filter /FlateDecode /Length {} >>\nstream\n",
        data.len()
    )
    .into_bytes();
    stream.extend_from_slice(&data);
    stream.extend_from_slice(b"\nendstream");
    stream
}
