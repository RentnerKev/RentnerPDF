//! The JSON of a validation for `validateXmlInvoice()`, with camelCase
//! names like the JSON of a reading.

use super::super::json::{Fields, Object, object, profile, syntax};
use super::{Finding, NotValidatable, Report, RuleSet, Severity, Unchecked, Validation};

impl Fields for Finding {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("rule", self.rule);
        object.string(
            "severity",
            match self.severity {
                Severity::Error => "error",
                Severity::Warning => "warning",
            },
        );
        object.strings("fields", self.fields);
        object.string("message", &self.message);
        self.location.fields(object);
    }
}

impl Fields for Unchecked {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("code", self.code());
        object.string("message", &self.message());
    }
}

impl Fields for Report {
    fn fields(&self, object: &mut Object<'_>) {
        object.string("status", if self.is_valid() { "valid" } else { "invalid" });
        object.string("syntax", syntax(self.syntax));
        match self.profile {
            Some(known) => object.string("profile", profile(known)),
            None => object.null("profile"),
        }
        match &self.specification_id {
            Some(id) => object.string("specificationId", id),
            None => object.null("specificationId"),
        }
        object.string(
            "rules",
            match self.rules {
                RuleSet::En16931 => "EN 16931",
                RuleSet::XRechnung => "XRechnung 3.0.2",
            },
        );
        object.list("findings", &self.findings);
        object.list("unchecked", &self.unchecked);
        object.boolean("truncated", self.truncated);
    }
}

impl Fields for NotValidatable {
    fn fields(&self, object: &mut Object<'_>) {
        let name = profile(self.profile);
        object.string("status", "not-validatable");
        object.string("syntax", syntax(self.syntax));
        object.string("profile", name);
        object.string("specificationId", &self.specification_id);
        object.string(
            "message",
            &format!("The profile {name} does not conform to EN 16931, so its rules do not apply."),
        );
    }
}

impl Fields for Validation {
    fn fields(&self, object: &mut Object<'_>) {
        match self {
            Self::Checked(report) => report.fields(object),
            Self::NotValidatable(not_validatable) => not_validatable.fields(object),
            Self::Unsupported => object.string("status", "unsupported"),
            Self::Unreadable(unreadable) => unreadable.fields(object),
        }
    }
}

/// The JSON of a validation.
pub(super) fn validation(validation: &Validation) -> String {
    let mut out = String::new();
    object(&mut out, validation);
    out
}
