use super::*;

#[test]
fn checks_ibans_like_kosit() {
    assert!(is_iban("DE02120300000000202051"));
    assert!(is_iban("DE02 1203 0000 0000 2020 51"));
    assert!(!is_iban("DE03120300000000202051"));
    assert!(!is_iban("de02120300000000202051"));
    assert!(!is_iban("DE0"));
    assert!(!is_iban(""));
}

#[test]
fn reads_skonto_lines() {
    assert!(has_valid_skonto("Pay within 30 days."));
    assert!(has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.00#\n"));
    assert!(has_valid_skonto(
        "#SKONTO#TAGE=7#PROZENT=3.00#BASISBETRAG=-10.50#\n#SKONTO#TAGE=14#PROZENT=2.00#\nNet 30"
    ));
    assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.00#"));
    assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2#\n"));
    assert!(!has_valid_skonto("#SKONTO#TAGE=14#PROZENT=2.000#\n"));
    assert!(!has_valid_skonto("#skonto#TAGE=14#PROZENT=2.00#\n"));
}

#[test]
fn checks_contacts_and_urls() {
    assert!(is_telephone("+49 30 123"));
    assert!(!is_telephone("+49"));
    assert!(is_email("a.b@example.co.uk"));
    assert!(!is_email("a@example"));
    assert!(!is_email("a@@example.com"));
    assert!(!is_email("a@example..com"));
    assert!(!is_email("a b@example.com"));
    assert!(is_url("https://example.com"));
    assert!(!is_url("h:"));
    assert!(!is_url(" https://example.com"));
    assert!(has_shape("2026-12-01", "9999-99-99"));
    assert!(!has_shape("2026-12-01Z", "9999-99-99"));
}
