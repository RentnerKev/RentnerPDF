use super::{Error, FontTables};

#[test]
fn cff_directory_padding_and_head_adjustment() -> Result<(), Error> {
    let mut tables = FontTables::default();
    tables.add(b"CFF ", &[0x81, 4, 0xfe][..]);
    tables.add(b"head", &[0, 0, 0, 1, 0, 0, 0, 0, 9, 9, 9, 9][..]);
    // Complete sfnt produced by write-fonts 0.48.1 for these tables.
    let expected = [
        b"OTTO".as_slice(),
        &[0, 2, 0, 32, 0, 1, 0, 0],
        b"CFF ",
        &[0x81, 4, 0xfe, 0, 0, 0, 0, 56, 0, 0, 0, 3],
        b"head",
        &[0, 0, 0, 1, 0, 0, 0, 44, 0, 0, 0, 12],
        &[0, 0, 0, 1, 0, 0, 0, 0, 0xb4, 0xa3, 0xb7, 0x52],
        &[0x81, 4, 0xfe, 0],
    ]
    .concat();
    assert_eq!(tables.finish()?, expected);
    Ok(())
}
