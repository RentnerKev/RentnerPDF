use super::num_channels;

fn profile(signature: &[u8; 4]) -> Vec<u8> {
    let mut profile = vec![0; 128];
    profile[16..20].copy_from_slice(signature);
    profile
}

#[test]
fn the_signature_gives_the_number_of_channels() {
    assert_eq!(num_channels(&profile(b"GRAY")), Some(1));
    assert_eq!(num_channels(&profile(b"RGB ")), Some(3));
    assert_eq!(num_channels(&profile(b"Lab ")), Some(3));
    assert_eq!(num_channels(&profile(b"CMYK")), Some(4));
    assert_eq!(num_channels(&profile(b"5CLR")), None);
}

#[test]
fn a_truncated_profile_has_no_channels() {
    assert_eq!(num_channels(b"too short"), None);
}
