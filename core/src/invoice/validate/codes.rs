//! The code lists of EN 16931 that the rules BR-CL check. Most are tables
//! that scripts/generate-invoice-code-lists.ts generates from the code lists
//! of the European Commission (`codes/lists.rs`); two tiny restrictions of
//! UNTDID lists that the Commission's files lack are written here.

mod lists;

/// A code list of EN 16931.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum CodeList {
    /// UNTDID 1001: the invoice and credit note type codes.
    DocumentType,
    /// The credit note type codes of UNTDID 1001.
    CreditNoteType,
    /// ISO 4217 alpha-3 currency codes.
    Currency,
    /// UNTDID 1153 reference code qualifiers.
    Reference,
    /// UNTDID 4451 text subject codes.
    TextSubject,
    /// The text subject codes that UBL accepts: an older UNTDID 4451.
    UblTextSubject,
    /// ISO 6523 ICD identifier schemes.
    Icd,
    /// UNTDID 7143 item type identification codes.
    ItemType,
    /// ISO 3166-1 alpha-2 country codes.
    Country,
    /// The country codes that CII accepts: AN in place of SS.
    CiiCountry,
    /// UNTDID 4461 payment means codes.
    PaymentMeans,
    /// UNTDID 5305 VAT category codes.
    VatCategory,
    /// UNTDID 5189 allowance reason codes.
    AllowanceReason,
    /// UNTDID 7161 charge reason codes.
    ChargeReason,
    /// UN/ECE Recommendations 20 and 21: units of measure.
    Unit,
    /// Electronic address schemes (EAS).
    Eas,
    /// VAT exemption reason codes (VATEX), in capitals.
    Vatex,
    /// The MIME types of attachments.
    Mime,
    /// UNTDID 2005 restricted to 3, 35 and 432: the VAT point date code
    /// (BT-8) of UBL.
    TaxPointDate,
    /// UNTDID 2475 restricted to 5, 29 and 72: the VAT point date code
    /// (BT-8) of CII.
    DueDate,
}

impl CodeList {
    /// The name of the list in messages.
    pub(super) fn name(self) -> &'static str {
        match self {
            Self::DocumentType => "UNTDID 1001",
            Self::CreditNoteType => "the credit note codes of UNTDID 1001",
            Self::Currency => "ISO 4217",
            Self::Reference => "UNTDID 1153",
            Self::TextSubject | Self::UblTextSubject => "UNTDID 4451",
            Self::Icd => "ISO 6523 ICD",
            Self::ItemType => "UNTDID 7143",
            Self::Country | Self::CiiCountry => "ISO 3166-1 alpha-2",
            Self::PaymentMeans => "UNTDID 4461",
            Self::VatCategory => "UNTDID 5305",
            Self::AllowanceReason => "UNTDID 5189",
            Self::ChargeReason => "UNTDID 7161",
            Self::Unit => "UN/ECE Recommendations 20 and 21",
            Self::Eas => "the EAS list",
            Self::Vatex => "the VATEX list",
            Self::Mime => "the MIME types of EN 16931",
            Self::TaxPointDate => "UNTDID 2005 (3, 35 or 432)",
            Self::DueDate => "UNTDID 2475 (5, 29 or 72)",
        }
    }
}

/// True if `code` is in the list, compared exactly.
pub(super) fn contains(list: CodeList, code: &str) -> bool {
    let table = match list {
        CodeList::Vatex => {
            return code
                .strip_prefix("VATEX-")
                .is_some_and(|rest| lists::VATEX.split(' ').any(|entry| entry == rest));
        }
        CodeList::Mime => return lists::MIME.split(' ').any(|entry| entry == code),
        // EN 16931 restricts UNTDID 2005 to these codes, and the CII binding
        // UNTDID 2475; the Commission's files have neither list.
        CodeList::TaxPointDate => return matches!(code, "3" | "35" | "432"),
        CodeList::DueDate => return matches!(code, "5" | "29" | "72"),
        // The lists of the pinned KoSIT configuration differ by syntax here.
        CodeList::UblTextSubject => {
            return contains(CodeList::TextSubject, code)
                && !lists::UBL_TEXT_SUBJECTS_MISSING
                    .split(' ')
                    .any(|entry| entry == code);
        }
        CodeList::CiiCountry => {
            return code == lists::CII_COUNTRY_ADDED
                || code != lists::CII_COUNTRY_REMOVED && contains(CodeList::Country, code);
        }
        CodeList::DocumentType => &lists::DOCUMENT_TYPES,
        CodeList::CreditNoteType => &lists::CREDIT_NOTE_TYPES,
        CodeList::Currency => &lists::CURRENCIES,
        CodeList::Reference => &lists::REFERENCES,
        CodeList::TextSubject => &lists::TEXT_SUBJECTS,
        CodeList::Icd => &lists::ICD,
        CodeList::ItemType => &lists::ITEM_TYPES,
        CodeList::Country => &lists::COUNTRIES,
        CodeList::PaymentMeans => &lists::PAYMENT_MEANS,
        CodeList::VatCategory => &lists::VAT_CATEGORIES,
        CodeList::AllowanceReason => &lists::ALLOWANCE_REASONS,
        CodeList::ChargeReason => &lists::CHARGE_REASONS,
        CodeList::Unit => &lists::UNITS,
        CodeList::Eas => &lists::EAS,
    };
    key(code).is_some_and(|key| table.contains(key))
}

/// The country codes of ISO 3166-1 alpha-2, each as its two letters.
pub(super) fn countries() -> impl Iterator<Item = [u8; 2]> {
    lists::COUNTRIES.keys().filter_map(|key| {
        let mut symbols = key.checked_sub(10_000)?;
        let mut code = [0; 2];
        // Two-letter codes have no third symbol: their key ends in 0.
        symbols /= 37;
        for byte in code.iter_mut().rev() {
            *byte = match u8::try_from(symbols % 37).ok()? {
                symbol @ 1..=10 => b'0' + symbol - 1,
                symbol @ 11..=36 => b'A' + symbol - 11,
                _ => return None,
            };
            symbols /= 37;
        }
        Some(code)
    })
}

/// The key of a code in a table: four digits as their number, one to three
/// digits and capital letters in base 37 (0 for no character) above 10,000.
/// scripts/generate-invoice-code-lists.ts computes the same keys.
fn key(code: &str) -> Option<u16> {
    let bytes = code.as_bytes();
    if bytes.len() == 4 {
        return bytes.iter().try_fold(0, |key: u16, byte| {
            byte.is_ascii_digit()
                .then(|| key * 10 + u16::from(byte - b'0'))
        });
    }
    if bytes.is_empty() || bytes.len() > 3 {
        return None;
    }
    let mut key = 0;
    for index in 0..3 {
        let symbol = match bytes.get(index) {
            None => 0,
            Some(byte @ b'0'..=b'9') => byte - b'0' + 1,
            Some(byte @ b'A'..=b'Z') => byte - b'A' + 11,
            Some(_) => return None,
        };
        key = key * 37 + u16::from(symbol);
    }
    Some(10_000 + key)
}

/// A sorted list of keys in blocks: the first key of each block in full,
/// the others as the difference to the key before, one byte below 0x80,
/// else two bytes with the high bit of the first set.
struct Table {
    /// The first key of each block.
    heads: &'static [u16],
    /// Where the differences of each block start in `deltas`.
    offsets: &'static [u16],
    deltas: &'static [u8],
}

impl Table {
    fn contains(&self, key: u16) -> bool {
        let block = self.heads.partition_point(|&head| head <= key);
        block
            .checked_sub(1)
            .is_some_and(|block| self.block(block).find(|&code| code >= key) == Some(key))
    }

    /// Every key in order.
    fn keys(&self) -> impl Iterator<Item = u16> + '_ {
        (0..self.heads.len()).flat_map(|block| self.block(block))
    }

    /// The keys of a block in order.
    fn block(&self, index: usize) -> impl Iterator<Item = u16> + '_ {
        let offset = |index: usize| self.offsets.get(index).map(|&offset| usize::from(offset));
        let end = offset(index + 1).unwrap_or(self.deltas.len());
        let mut deltas = offset(index)
            .and_then(|start| self.deltas.get(start..end))
            .unwrap_or_default()
            .iter();
        let mut next = self.heads.get(index).copied();
        std::iter::from_fn(move || {
            let key = next?;
            next = match deltas.next() {
                None => None,
                Some(&delta) if delta < 0x80 => key.checked_add(u16::from(delta)),
                Some(&high) => deltas.next().and_then(|&low| {
                    key.checked_add((u16::from(high & 0x7F) << 8) | u16::from(low))
                }),
            };
            Some(key)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{CodeList, contains, countries};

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
            (CodeList::CiiCountry, "AN"),
            (CodeList::CiiCountry, "DE"),
            (CodeList::UblTextSubject, "AAI"),
            (CodeList::Currency, "STD"),
            (CodeList::Eas, "0219"),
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
            assert!(contains(list, code), "{list:?} {code}");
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
            (CodeList::CiiCountry, "SS"),
            (CodeList::UblTextSubject, "BAT"),
            (CodeList::Currency, "STN"),
            (CodeList::Unit, "C6"),
            (CodeList::Unit, "ZZZZ"),
            (CodeList::Eas, "EM "),
            (CodeList::Vatex, "VATEX-EU"),
            (CodeList::Vatex, "EU-AE"),
            (CodeList::Mime, "application/xml"),
            (CodeList::TaxPointDate, "5"),
            (CodeList::DueDate, "3"),
        ] {
            assert!(!contains(list, code), "{list:?} {code}");
        }
    }

    #[test]
    fn spells_out_every_country() {
        let codes: Vec<[u8; 2]> = countries().collect();
        assert!(codes.len() > 240);
        assert!(codes.contains(b"DE") && codes.contains(b"1A") && codes.contains(b"ZW"));
        assert!(codes.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
