use super::{Cen, CodeList, contains, countries};

const RELEASES: [Cen; 2] = [Cen::V1_3_16, Cen::V1_3_17];

#[test]
fn finds_codes_of_every_kind_of_table() {
    for (list, code) in [
        (CodeList::DocumentType, "380"),
        (CodeList::CreditNoteType, "381"),
        (CodeList::Currency, "EUR"),
        (CodeList::Reference, "AAA"),
        (CodeList::TextSubject, "AAI"),
        (CodeList::Icd, "0002"),
        (CodeList::Icd, "0088"),
        (CodeList::ItemType, "STI"),
        (CodeList::Country, "DE"),
        (CodeList::Country, "1A"),
        (CodeList::Country, "SS"),
        (CodeList::CiiCountry, "DE"),
        (CodeList::UblTextSubject, "AAI"),
        (CodeList::PaymentMeans, "58"),
        (CodeList::PaymentMeans, "ZZZ"),
        (CodeList::VatCategory, "S"),
        (CodeList::VatCategory, "AE"),
        (CodeList::VatCategory, "B"),
        (CodeList::AllowanceReason, "95"),
        (CodeList::ChargeReason, "FC"),
        (CodeList::Unit, "C62"),
        (CodeList::Unit, "HUR"),
        (CodeList::Unit, "XPP"),
        (CodeList::Eas, "0204"),
        (CodeList::Eas, "EM"),
        (CodeList::Vatex, "VATEX-EU-AE"),
        (CodeList::Mime, "application/pdf"),
        (CodeList::TaxPointDate, "432"),
        (CodeList::DueDate, "72"),
    ] {
        for cen in RELEASES {
            assert!(contains(list, code, cen), "{list:?} {code} {cen:?}");
        }
    }
    for (list, code) in [
        (CodeList::DocumentType, "999"),
        (CodeList::DocumentType, "0380"),
        (CodeList::CreditNoteType, "380"),
        (CodeList::Currency, "EURO"),
        (CodeList::Currency, "eur"),
        (CodeList::Currency, ""),
        (CodeList::Icd, "0001"),
        (CodeList::Icd, "88"),
        (CodeList::Country, "EL"),
        (CodeList::Country, "D"),
        (CodeList::Country, "AN"),
        (CodeList::Unit, "C6"),
        (CodeList::Unit, "ZZZZ"),
        (CodeList::Eas, "EM "),
        (CodeList::Vatex, "VATEX-EU"),
        (CodeList::Vatex, "VATEX-"),
        (CodeList::UblTextSubject, ""),
        (CodeList::Vatex, "EU-AE"),
        (CodeList::Mime, "application/xml"),
        (CodeList::TaxPointDate, "5"),
        (CodeList::DueDate, "3"),
    ] {
        for cen in RELEASES {
            assert!(!contains(list, code, cen), "{list:?} {code} {cen:?}");
        }
    }
}

#[test]
fn tells_the_releases_apart() {
    for (list, code) in [
        (CodeList::Currency, "STN"),
        (CodeList::Eas, "9960"),
        (CodeList::Icd, "0249"),
        (CodeList::Icd, "0251"),
        (CodeList::Vatex, "VATEX-ES-IGIC11"),
        (CodeList::Vatex, "VATEX-ES-IVA23/24"),
        (CodeList::Vatex, "VATEX-ES-OTROS"),
        (CodeList::CiiCountry, "SS"),
        (CodeList::UblTextSubject, "BAT"),
        (CodeList::UblTextSubject, "CCO"),
    ] {
        assert!(contains(list, code, Cen::V1_3_17), "{list:?} {code}");
        assert!(!contains(list, code, Cen::V1_3_16), "{list:?} {code}");
    }
    for (list, code) in [
        (CodeList::Currency, "STD"),
        (CodeList::Eas, "0219"),
        (CodeList::Eas, "0220"),
        (CodeList::CiiCountry, "AN"),
    ] {
        assert!(!contains(list, code, Cen::V1_3_17), "{list:?} {code}");
        assert!(contains(list, code, Cen::V1_3_16), "{list:?} {code}");
    }
}

#[test]
fn spells_out_every_country() {
    let codes: Vec<[u8; 2]> = countries().collect();
    assert!(codes.len() > 240);
    assert!(codes.contains(b"DE") && codes.contains(b"1A") && codes.contains(b"ZW"));
    assert!(codes.windows(2).all(|pair| pair[0] < pair[1]));
}
