//! Which rules apply to an invoice, by its specification identifier
//! (BT-24), and what the validation leaves unchecked.

use super::super::model::{Invoice, Profile};

/// The rules that a validation applies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleSet {
    /// EN 16931 with its CII or UBL binding.
    En16931,
    /// EN 16931 and XRechnung 3.0.2.
    XRechnung,
}

/// A part of an invoice that the validation did not check.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Unchecked {
    /// Factur-X and ZUGFeRD: the schema of the profile, which allows less
    /// than the full CII schema that the structure was checked against.
    ProfileSchema,
    /// EXTENDED: the rules of the profile for its data beyond EN 16931,
    /// such as sub-invoice lines and further parties and references.
    ExtendedRules,
    /// The extension of XRechnung: its rules (BR-DEX).
    XRechnungExtension,
    /// XRechnung for the Clean Vehicles Directive: its rules (BR-DE-CVD).
    XRechnungCvd,
    /// An unknown specification: its rules beyond EN 16931.
    UnknownSpecification,
    /// Warnings of the syntax binding about elements that EN 16931 does not
    /// use (UBL-CR and the warnings of CII-SR).
    UnusedElements,
}

impl Unchecked {
    /// A machine-readable name.
    #[must_use]
    pub fn code(self) -> &'static str {
        match self {
            Self::ProfileSchema => "profile-schema",
            Self::ExtendedRules => "extended-rules",
            Self::XRechnungExtension => "xrechnung-extension",
            Self::XRechnungCvd => "xrechnung-cvd",
            Self::UnknownSpecification => "unknown-specification",
            Self::UnusedElements => "unused-elements",
        }
    }

    /// What was not checked, in a sentence.
    #[must_use]
    pub fn message(self) -> &'static str {
        match self {
            Self::ProfileSchema => {
                "The structure was checked against the full CII schema, not against the narrower schema of the Factur-X profile."
            }
            Self::ExtendedRules => {
                "Data of the EXTENDED profile beyond EN 16931 was checked against the CII schema only, not against the rules of the EXTENDED profile."
            }
            Self::XRechnungExtension => {
                "The rules of the XRechnung extension (BR-DEX) were not checked."
            }
            Self::XRechnungCvd => {
                "The rules of XRechnung for the Clean Vehicles Directive (BR-DE-CVD) were not checked."
            }
            Self::UnknownSpecification => {
                "The specification identifier is unknown: only the rules of EN 16931 were checked."
            }
            Self::UnusedElements => {
                "Elements that EN 16931 does not use get no warnings (UBL-CR and the warnings of CII-SR)."
            }
        }
    }
}

/// The rules of an invoice and what they leave unchecked.
pub(super) struct Scope {
    pub(super) rules: RuleSet,
    pub(super) unchecked: Vec<Unchecked>,
}

fn contains(id: &str, part: &str) -> bool {
    id.to_ascii_lowercase().contains(part)
}

/// The scope of the invoice, or its profile when the validation does not
/// apply to it.
pub(super) fn of(invoice: &Invoice) -> Result<Scope, Profile> {
    let id = invoice
        .specification_id
        .as_ref()
        .map_or("", |id| id.value.as_str());
    let mut unchecked = Vec::new();
    let rules = match invoice.profile {
        Some(profile @ (Profile::Minimum | Profile::BasicWl)) => return Err(profile),
        Some(Profile::XRechnung) => {
            if contains(id, "kosit:extension:xrechnung") {
                unchecked.push(Unchecked::XRechnungExtension);
            }
            if contains(id, "xrechnung:cvd") {
                unchecked.push(Unchecked::XRechnungCvd);
            }
            RuleSet::XRechnung
        }
        Some(Profile::Basic) => {
            unchecked.push(Unchecked::ProfileSchema);
            RuleSet::En16931
        }
        Some(Profile::Extended) => {
            unchecked.push(Unchecked::ProfileSchema);
            unchecked.push(Unchecked::ExtendedRules);
            RuleSet::En16931
        }
        Some(Profile::En16931) => RuleSet::En16931,
        None => {
            if !id.trim().is_empty() {
                unchecked.push(Unchecked::UnknownSpecification);
            }
            RuleSet::En16931
        }
    };
    unchecked.push(Unchecked::UnusedElements);
    Ok(Scope { rules, unchecked })
}
