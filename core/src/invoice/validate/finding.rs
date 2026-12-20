//! What the validation found: a broken rule with its fields and position.

use crate::xml::{Locations, Node};

use super::super::model::{Location, Value};

/// How much a finding matters.
#[derive(Clone, Copy, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
pub enum Severity {
    /// The XML is not valid for its profile.
    Error,
    /// The XML is valid, but should change.
    Warning,
}

/// A rule that the XML breaks.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Finding {
    /// The identifier of the rule in its specification, such as `BR-CO-10`
    /// of EN 16931 or `BR-DE-15` of XRechnung. Structure findings of the
    /// schema have identifiers of their own that start with `XSD-`.
    pub rule: &'static str,
    pub severity: Severity,
    /// The business terms and groups of EN 16931 that the rule concerns,
    /// such as `BT-106`; empty for rules of the syntax.
    pub fields: &'static [&'static str],
    /// What is wrong and how to fix it.
    pub message: String,
    /// The element that breaks the rule, or the group that lacks it.
    pub location: Location,
}

/// The most findings of one validation; later ones are dropped.
pub(super) const MAX_FINDINGS: usize = 1000;

/// The bytes that the paths of findings may take, besides those of the
/// values: the findings of elements compute their own.
const PATH_BUDGET: usize = 1 << 20;

/// The findings of one validation, at most [`MAX_FINDINGS`].
pub(super) struct Findings<'a> {
    list: Vec<Finding>,
    truncated: bool,
    locations: &'a Locations,
    path_budget: usize,
}

impl<'a> Findings<'a> {
    pub(super) fn new(locations: &'a Locations) -> Self {
        Self {
            list: Vec::new(),
            truncated: false,
            locations,
            path_budget: PATH_BUDGET,
        }
    }

    pub(super) fn into_parts(self) -> (Vec<Finding>, bool) {
        (self.list, self.truncated)
    }

    /// Adds a finding at `location`.
    pub(super) fn push(
        &mut self,
        rule: &'static str,
        severity: Severity,
        fields: &'static [&'static str],
        location: &Location,
        message: impl Into<String>,
    ) {
        if self.list.len() >= MAX_FINDINGS {
            self.truncated = true;
            return;
        }
        self.list.push(Finding {
            rule,
            severity,
            fields,
            message: message.into(),
            location: location.clone(),
        });
    }

    /// Adds an error at `location`.
    pub(super) fn error(
        &mut self,
        rule: &'static str,
        fields: &'static [&'static str],
        location: &Location,
        message: impl Into<String>,
    ) {
        self.push(rule, Severity::Error, fields, location, message);
    }

    /// Adds a warning at `location`.
    pub(super) fn warning(
        &mut self,
        rule: &'static str,
        fields: &'static [&'static str],
        location: &Location,
        message: impl Into<String>,
    ) {
        self.push(rule, Severity::Warning, fields, location, message);
    }

    /// Adds an error at the value when there is one, else at `fallback`.
    pub(super) fn error_at(
        &mut self,
        rule: &'static str,
        fields: &'static [&'static str],
        value: Option<&Value>,
        fallback: &Location,
        message: impl Into<String>,
    ) {
        let location = value.map_or(fallback, |value| &value.location);
        self.error(rule, fields, location, message);
    }

    /// True once the findings reached [`MAX_FINDINGS`]: checks may stop.
    pub(super) fn full(&self) -> bool {
        self.list.len() >= MAX_FINDINGS
    }

    /// The location of an element of the XML, with an empty path beyond the
    /// budget of the paths.
    pub(super) fn location_of(&mut self, node: Node<'_, '_>) -> Location {
        let (line, column) = self.locations.line_column(node);
        let length = self.locations.path_len(node);
        let mut path = String::new();
        if length <= self.path_budget {
            self.path_budget -= length;
            path.reserve_exact(length);
            self.locations.write_path(node, &mut path);
        }
        Location { line, column, path }
    }
}
