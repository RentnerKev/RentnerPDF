use super::*;

#[test]
#[allow(clippy::expect_used, reason = "fixed 16-byte AES test key")]
fn aes_decodes_empty_and_iv_only_inputs_and_rejects_malformed() {
    let key = [0x42u8; 16];
    let aes = Aes::new(&key).expect("16-byte AES key");
    let cipher = ObjectCipher::Aes128(aes);
    let mut out = Vec::new();
    assert!(cipher.decode_into(&[], &mut out).is_ok());
    assert!(out.is_empty());
    assert!(cipher.decode_into(&[0u8; 16], &mut out).is_ok());
    assert!(out.is_empty());
    assert!(matches!(
        cipher.decode_into(&[0u8; 15], &mut out),
        Err(Error::InvalidPdf)
    ));
    assert!(matches!(
        cipher.decode_into(&[0u8; 31], &mut out),
        Err(Error::InvalidPdf)
    ));
}
