use super::*;

#[test]
fn the_bundled_profile_parses() {
    assert!(CMYK_TRANSFORM.is_some());
    let mut output = [0; 3];
    DeviceCmyk
        .convert(&[0, 0, 0, 0], &mut output)
        .expect("converts");
    assert!(output.iter().all(|value| *value > 200), "{output:?}");
}
