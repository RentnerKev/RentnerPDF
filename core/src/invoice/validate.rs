//! Experimental: checks the XML of an electronic invoice against EN 16931
//! and, for XRechnung, against XRechnung 3.0.2, in CII and UBL.
//!
//! The validation reads the XML like [`super::read`] and checks three
//! layers: the structure against tables generated from the official XML
//! schemas, the rules of the syntax binding, and the business rules of
//! EN 16931 (calculations and code lists included) and of XRechnung
//! (BR-DE). Each finding has the rule's identifier from its specification,
//! a message of RentnerPDF's own, the fields and the position in the XML.
//!
//! Factur-X and ZUGFeRD MINIMUM and BASIC WL do not conform to EN 16931:
//! the validation reports them as not validatable instead of invalid.
//!
//! ```
//! use rentnerpdf::invoice::{Limits, Source, Validation, validate};
//!
//! let xml = r#"<Invoice xmlns="urn:oasis:names:specification:ubl:schema:xsd:Invoice-2"
//!     xmlns:cbc="urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2">
//!     <cbc:CustomizationID>urn:cen.eu:en16931:2017</cbc:CustomizationID>
//!     <cbc:ID>RE-1</cbc:ID></Invoice>"#;
//! let Validation::Checked(report) = validate(Source::Text(xml), &Limits::default()) else {
//!     unreachable!("a UBL invoice");
//! };
//! assert!(!report.is_valid());
//! assert!(report.findings.iter().any(|finding| finding.rule == "BR-03"));
//! ```

mod codes;
mod decimal;
mod finding;
mod json;
mod rules;
mod scope;
mod structure;

#[cfg(test)]
mod tests;

pub use finding::{Finding, Severity};
pub use scope::{RuleSet, Unchecked};
pub use structure::NewerElements;

use super::model::{Profile, Syntax};
use super::query::Paths;
use super::{Limits, Reading, Source, Unreadable, parse};
use finding::Findings;

/// The result of [`validate`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Validation {
    /// The XML was checked; it is valid without errors among the findings.
    Checked(Box<Report>),
    /// A profile that does not conform to EN 16931: Factur-X and ZUGFeRD
    /// MINIMUM and BASIC WL.
    NotValidatable(NotValidatable),
    /// XML of another kind or version, for example ZUGFeRD 1.0 or Order-X.
    Unsupported,
    /// No well-formed XML that the reader accepts.
    Unreadable(Unreadable),
}

impl Validation {
    /// The JSON that `validateXmlInvoice()` parses.
    #[must_use]
    pub fn to_json(&self) -> String {
        json::validation(self)
    }
}

/// The findings of a validation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Report {
    pub syntax: Syntax,
    /// The known profile, None for an unknown specification identifier.
    pub profile: Option<Profile>,
    /// The specification identifier (BT-24) as the XML has it.
    pub specification_id: Option<String>,
    /// The rules that the validation applied.
    pub rules: RuleSet,
    /// Errors and warnings in the order of the checks: structure, syntax,
    /// then business rules.
    pub findings: Vec<Finding>,
    /// What the validation did not check, for example the parts of the
    /// EXTENDED profile beyond EN 16931.
    pub unchecked: Vec<Unchecked>,
    /// True when there were more than 1,000 findings: the checks left out
    /// the rest. An error among them takes the place of the last warning,
    /// so that [`Report::is_valid`] stays right.
    pub truncated: bool,
}

impl Report {
    /// True without errors among the findings.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.findings
            .iter()
            .all(|finding| finding.severity != Severity::Error)
    }
}

/// An invoice of a profile that the validation does not check.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NotValidatable {
    pub syntax: Syntax,
    pub profile: Profile,
    pub specification_id: String,
}

/// Checks the XML of an electronic invoice against the rules of its
/// profile: EN 16931, and XRechnung 3.0.2 for XRechnung.
#[must_use]
pub fn validate(source: Source<'_>, limits: &Limits) -> Validation {
    let result = parse(source, limits, Paths::Deferred, |parsed| {
        let invoice = parsed.invoice()?;
        let specification_id = invoice.specification_id.as_ref().map(|id| id.value.clone());
        let mut scope = match scope::of(&invoice) {
            Ok(scope) => scope,
            Err(profile) => {
                return Ok(Validation::NotValidatable(NotValidatable {
                    syntax: invoice.syntax,
                    profile,
                    specification_id: specification_id.unwrap_or_default(),
                }));
            }
        };
        let reader = parsed.reader();
        let mut findings = Findings::new(reader.locations(), parsed.root);
        let newer = structure::check(parsed.root, parsed.syntax, scope.newer_cii, &mut findings);
        if !newer.is_empty() {
            scope.unchecked.insert(0, Unchecked::NewerElements(newer));
        }
        rules::check(
            &rules::Context {
                invoice: &invoice,
                root: parsed.root,
                rules: scope.rules,
                has_newer_elements: !newer.is_empty(),
            },
            &mut findings,
        );
        let (findings, truncated) = findings.into_parts();
        Ok(Validation::Checked(Box::new(Report {
            syntax: invoice.syntax,
            profile: invoice.profile,
            specification_id,
            rules: scope.rules,
            findings,
            unchecked: scope.unchecked,
            truncated,
        })))
    });
    match result {
        Ok(Ok(validation)) => validation,
        Ok(Err(reading)) | Err(reading) => match reading {
            Reading::Unreadable(unreadable) => Validation::Unreadable(unreadable),
            Reading::Ready(_) | Reading::Unsupported => Validation::Unsupported,
        },
    }
}
