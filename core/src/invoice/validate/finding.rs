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
    /// True once an error was found, kept in the list or not.
    invalid: bool,
    locations: &'a Locations,
    root: Node<'a, 'a>,
    path_budget: usize,
}

impl<'a> Findings<'a> {
    pub(super) fn new(locations: &'a Locations, root: Node<'a, 'a>) -> Self {
        Self {
            list: Vec::new(),
            truncated: false,
            invalid: false,
            locations,
            root,
            path_budget: PATH_BUDGET,
        }
    }

    pub(super) fn into_parts(self) -> (Vec<Finding>, bool) {
        (self.list, self.truncated)
    }

    /// Adds a finding at the `location` of a value or group of the model,
    /// whose path it completes (see [`Paths::Deferred`]).
    ///
    /// [`Paths::Deferred`]: super::super::query::Paths::Deferred
    pub(super) fn push(
        &mut self,
        rule: &'static str,
        severity: Severity,
        fields: &'static [&'static str],
        location: &Location,
        message: impl Into<String>,
    ) {
        let location = self.completed(severity, location);
        self.add(rule, severity, fields, location, message.into());
    }

    /// `location` with its whole path, if the list keeps the finding.
    fn completed(&self, severity: Severity, location: &Location) -> Location {
        let (line, column) = (location.line, location.column);
        let mut path = String::new();
        if self.keeps(severity)
            && let Some(element) = self.locations.element_at(self.root, (line, column))
        {
            self.locations.write_path(element, &mut path);
        }
        path.push_str(&location.path);
        Location { line, column, path }
    }

    fn add(
        &mut self,
        rule: &'static str,
        severity: Severity,
        fields: &'static [&'static str],
        location: Location,
        message: String,
    ) {
        let error = severity == Severity::Error;
        let finding = Finding {
            rule,
            severity,
            fields,
            message,
            location,
        };
        if self.list.len() < MAX_FINDINGS {
            self.invalid |= error;
            self.list.push(finding);
            return;
        }
        self.truncated = true;
        // Warnings that fill the list must not hide that the XML is
        // invalid: the last of them gives way to the first error.
        if error
            && !self.invalid
            && let Some(last) = self.list.last_mut()
        {
            self.invalid = true;
            *last = finding;
        }
    }

    /// True when the list keeps a finding of `severity`: while it has room,
    /// and for the first error once warnings fill it.
    pub(super) fn keeps(&self, severity: Severity) -> bool {
        self.list.len() < MAX_FINDINGS || (severity == Severity::Error && !self.invalid)
    }

    /// Adds a finding at an element, or at its attribute `attribute`. Only a
    /// finding that the list keeps computes its location, so that dropped
    /// findings do not use up the budget of the paths.
    pub(super) fn push_at(
        &mut self,
        rule: &'static str,
        severity: Severity,
        fields: &'static [&'static str],
        node: Node<'_, '_>,
        attribute: Option<&str>,
        message: impl Into<String>,
    ) {
        let mut location = Location::default();
        if self.keeps(severity) {
            location = self.location_of(node);
            if let Some(name) = attribute
                && !location.path.is_empty()
            {
                location.path.push_str("/@");
                location.path.push_str(name);
            }
        }
        self.add(rule, severity, fields, location, message.into());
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

    /// True once a finding was left out and the list holds an error: more
    /// findings change neither the list nor the result, so checks may
    /// stop. Until then they go on, so that a list of exactly
    /// [`MAX_FINDINGS`] is not truncated and an error after many warnings
    /// still counts.
    pub(super) fn full(&self) -> bool {
        self.truncated && self.invalid
    }

    /// The location of an element of the XML, with an empty path beyond the
    /// budget of the paths.
    fn location_of(&mut self, node: Node<'_, '_>) -> Location {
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
