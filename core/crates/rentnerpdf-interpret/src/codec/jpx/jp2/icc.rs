//! The colour space signature of an embedded ICC profile, adapted from `hayro-jpeg2000`'s
//! `jp2::icc` module. Only the number of channels is used.

/// The number of channels of an ICC profile, from the colour space signature in its header
/// (ICC.1, 7.2.6), or `None` for a signature upstream does not know.
pub(crate) fn num_channels(profile: &[u8]) -> Option<u8> {
    let channels = match profile.get(16..20)? {
        b"GRAY" | b"1CLR" => 1,
        b"XYZ " | b"Lab " | b"Luv " | b"YCbr" | b"Yxy " | b"LMS " | b"RGB " | b"HSV " | b"HLS "
        | b"CMY " | b"3CLR" => 3,
        b"CMYK" | b"4CLR" => 4,
        // There are more, but those should be the most important ones.
        _ => return None,
    };

    Some(channels)
}

#[cfg(test)]
mod tests {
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
}
