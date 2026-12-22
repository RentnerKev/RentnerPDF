//! Which rules apply to an invoice, by its specification identifier
//! (BT-24), and what the validation leaves unchecked.

use std::borrow::Cow;

use super::super::model::{Invoice, Profile, Syntax};
use super::structure::NewerElements;

/// The rules that a validation applies.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RuleSet {
    /// EN 16931 with its CII or UBL binding.
    En16931,
    /// EN 16931 and XRechnung 3.0.2.
    XRechnung,
}

/// The release of the CEN validation artefacts whose rules and code lists
/// of EN 16931 apply.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum Cen {
    V1_3_16,
    V1_3_17,
}

impl RuleSet {
    /// The latest release, but for XRechnung the one of the KoSIT
    /// configuration 3.0.2 (2026-08-31).
    pub(super) fn cen(self) -> Cen {
        match self {
            Self::En16931 => Cen::V1_3_17,
            Self::XRechnung => Cen::V1_3_16,
        }
    }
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
    /// Factur-X and ZUGFeRD BASIC and EXTENDED: elements of newer CII
    /// versions than D16B, with their content.
    NewerElements(NewerElements),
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
            Self::NewerElements(_) => "newer-elements",
            Self::UnusedElements => "unused-elements",
        }
    }

    /// What was not checked, in a sentence.
    #[must_use]
    pub fn message(self) -> Cow<'static, str> {
        Cow::Borrowed(match self {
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
            Self::NewerElements(elements) => {
                let mut message =
                    "These elements of newer CII versions than D16B were not checked:".to_owned();
                for (index, (parent, name)) in elements.iter().enumerate() {
                    message.push_str(if index == 0 { " " } else { ", " });
                    message.push_str(name);
                    message.push_str(" in ");
                    message.push_str(parent);
                }
                message.push('.');
                return Cow::Owned(message);
            }
            Self::UnusedElements => {
                "Elements that EN 16931 does not use get no warnings (UBL-CR and the warnings of CII-SR)."
            }
        })
    }
}

/// The rules of an invoice and what they leave unchecked.
pub(super) struct Scope {
    pub(super) rules: RuleSet,
    /// True for the profiles of Factur-X and ZUGFeRD alone, whose current
    /// schemas follow a newer CII version than D16B. The KoSIT Validator
    /// checks EN 16931 and XRechnung against D16B.
    pub(super) newer_cii: bool,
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
    let newer_cii = invoice.syntax == Syntax::Cii
        && matches!(invoice.profile, Some(Profile::Basic | Profile::Extended));
    Ok(Scope {
        rules,
        newer_cii,
        unchecked,
    })
}
