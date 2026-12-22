//! The rules of the syntax bindings of EN 16931: CII-SR and CII-DT for CII,
//! UBL-SR, UBL-DT and UBL-CR for UBL. They check the XML itself, such as
//! elements that may occur only once or attributes that EN 16931 does not
//! use, so they read the elements instead of the model.
//!
//! Most rules are rows of tables: a rule identifier and a path from the
//! element that a group selects. One walk visits every element and applies
//! the groups that select it. Rules that compare values or need a condition
//! of their own have code.
//!
//! The warnings about elements that EN 16931 does not use (UBL-CR and the
//! warnings of CII-SR) are left out, except those that XRechnung raises to
//! errors.

mod cii;
mod ubl;

#[cfg(test)]
mod tests;

use crate::invoice::model::Syntax;
use crate::invoice::query::{local_name, matches, namespace};
use crate::invoice::validate::finding::{Findings, Severity};
use crate::invoice::validate::scope::{Cen, RuleSet};
use crate::xml::{BUCKETS, Node, bucket};

use super::Context;

/// The elements that a group checks.
#[derive(Clone, Copy)]
enum Select {
    /// The root element.
    Root,
    /// The elements at the end of any of the paths, separated by one space
    /// each, wherever they are. The syntax bindings name absolute paths;
    /// the names here are unique in the schemas, so the elements are the
    /// same.
    Paths(&'static str),
    /// The elements whose local name ends with the local part of the
    /// qualified name, in its namespace; the prefix `*` stands for any.
    Suffix(&'static str),
}

impl Select {
    fn matches(self, element: Node<'_, '_>) -> bool {
        match self {
            Self::Root => element.parent().is_some_and(|parent| !parent.is_element()),
            Self::Paths(paths) => words(paths).any(|path| ends_with(element, path)),
            Self::Suffix(name) => {
                let Some((prefix, suffix)) = name.split_once(':') else {
                    return false;
                };
                if !element.local_name().ends_with(suffix) {
                    return false;
                }
                let uri = element.tag_name().namespace();
                prefix == "*" || (uri.is_some() && uri == namespace(prefix))
            }
        }
    }
}

/// What the path of a rule must select from the element of its group.
#[derive(Clone, Copy)]
enum Kind {
    /// Nothing: EN 16931 does not use the element or attribute.
    Absent,
    /// Nothing, unless the element of the group passes the test.
    AbsentUnless(fn(Node<'_, '_>) -> bool),
    /// At most one element.
    AtMostOnce,
    /// At most one element that passes the test.
    AtMostOnceWhere(fn(Node<'_, '_>) -> bool),
    /// Exactly one element.
    ExactlyOnce,
    /// At least one element.
    Required,
    /// Elements with the same text, wherever below the element of the group
    /// they end the path: exactly the same or, when `normalized`, the same
    /// apart from white space (`normalize-space`).
    Same { normalized: bool },
}

/// When a rule applies and how much it matters.
#[derive(Clone, Copy)]
enum Level {
    Error,
    Warning,
    /// An error under the rules of XRechnung: a warning of the syntax
    /// binding that its scenario raises, or a rule that only the release
    /// 1.3.16 of the artefacts has; else not reported.
    XRechnung,
    /// An error of the artefacts since 1.3.17, which XRechnung does not use
    /// yet; not reported there.
    Since1_3_17,
}

/// The checks of a group.
#[derive(Clone, Copy)]
enum Check {
    /// Rules of one kind and level: pairs of a rule identifier and a path,
    /// separated by one space each. A path names elements separated by `/`
    /// (see [`is`]); a last step `@name` stands for the elements with that
    /// attribute (without a namespace).
    Rules(Kind, Level, &'static str),
    /// Rules with code of their own.
    Custom(fn(&mut Run<'_, '_, '_, '_>, Node<'_, '_>)),
}

/// Checks of the elements that a group selects.
struct Group {
    select: Select,
    /// A further condition on the selected elements.
    when: Option<fn(Node<'_, '_>) -> bool>,
    checks: &'static [Check],
}

impl Group {
    const fn new(select: Select, checks: &'static [Check]) -> Self {
        Self {
            select,
            when: None,
            checks,
        }
    }

    const fn when(
        select: Select,
        when: fn(Node<'_, '_>) -> bool,
        checks: &'static [Check],
    ) -> Self {
        Self {
            select,
            when: Some(when),
            checks,
        }
    }
}

/// One check of an invoice.
struct Run<'r, 'f, 'a, 'input> {
    findings: &'r mut Findings<'f>,
    root: Node<'a, 'input>,
    /// True under the rules of XRechnung.
    xrechnung: bool,
    /// True for the extension of XRechnung, whose scenario leaves
    /// UBL-CR-646 a mere note.
    extension: bool,
    /// Whether an invoiced quantity has a unit code, once a rule asked.
    billed_units: Option<bool>,
}

impl Run<'_, '_, '_, '_> {
    fn report(
        &mut self,
        rule: &'static str,
        severity: Severity,
        element: Node<'_, '_>,
        message: String,
    ) {
        self.findings
            .push_at(rule, severity, &[], element, None, message);
    }

    /// Checks one rule on an element, such as a row of a table.
    fn rule(
        &mut self,
        kind: Kind,
        severity: Severity,
        rule: &'static str,
        element: Node<'_, '_>,
        path: &str,
    ) {
        if let Some((node, before, after)) = broken(kind, element, path) {
            let (subject, name) = match path.strip_prefix('@') {
                Some(name) => ("The attribute ", name),
                None => ("", path),
            };
            self.report(rule, severity, node, text(&[before, subject, name, after]));
        }
    }

    fn error(&mut self, rule: &'static str, element: Node<'_, '_>, message: &str) {
        self.report(rule, Severity::Error, element, message.to_owned());
    }
}

/// What to check on the elements of a group: a check of its tables that
/// the document can break.
enum Task {
    /// One row of a table.
    Rule {
        kind: Kind,
        severity: Severity,
        rule: &'static str,
        path: &'static str,
    },
    Custom(fn(&mut Run<'_, '_, '_, '_>, Node<'_, '_>)),
}

impl Task {
    fn run(&self, run: &mut Run<'_, '_, '_, '_>, element: Node<'_, '_>) {
        match *self {
            Self::Rule {
                kind,
                severity,
                rule,
                path,
            } => run.rule(kind, severity, rule, element, path),
            Self::Custom(custom) => custom(run, element),
        }
    }
}

/// The checks of a group that apply under the rules of the invoice, without
/// the rules on elements that the document does not have: most rules forbid
/// or limit elements that hardly any invoice has.
fn tasks(group: &Group, root: Node<'_, '_>, rules: RuleSet) -> Vec<Task> {
    let mut tasks = Vec::new();
    for check in group.checks {
        let (kind, level, rows) = match *check {
            Check::Rules(kind, level, rows) => (kind, level, rows),
            Check::Custom(custom) => {
                tasks.push(Task::Custom(custom));
                continue;
            }
        };
        let severity = match level {
            Level::Error => Severity::Error,
            Level::Warning => Severity::Warning,
            Level::XRechnung if rules == RuleSet::XRechnung => Severity::Error,
            Level::Since1_3_17 if rules.cen() == Cen::V1_3_17 => Severity::Error,
            Level::XRechnung | Level::Since1_3_17 => continue,
        };
        // Without an element at the end of its path, the document keeps a
        // rule of these kinds and breaks one of the others.
        let needs_element = match kind {
            Kind::Absent
            | Kind::AbsentUnless(_)
            | Kind::AtMostOnce
            | Kind::AtMostOnceWhere(_)
            | Kind::Same { .. } => true,
            Kind::ExactlyOnce | Kind::Required => false,
        };
        for (rule, path) in pairs(rows) {
            let reachable = || {
                path.split('/')
                    .all(|step| step.starts_with('@') || root.document_may_have(local_name(step)))
            };
            if !needs_element || reachable() {
                tasks.push(Task::Rule {
                    kind,
                    severity,
                    rule,
                    path,
                });
            }
        }
    }
    tasks
}

/// Checks the rules of the syntax binding of the invoice.
pub(super) fn check(context: &Context<'_, '_>, findings: &mut Findings<'_>) {
    let extension = context.invoice.specification_id.as_ref().is_some_and(|id| {
        id.value
            .to_ascii_lowercase()
            .contains("kosit:extension:xrechnung")
    });
    let groups = match context.invoice.syntax {
        Syntax::Cii => cii::GROUPS,
        Syntax::UblInvoice | Syntax::UblCreditNote => ubl::GROUPS,
    };
    let root = context.root;
    let mut run = Run {
        findings,
        root,
        xrechnung: context.rules == RuleSet::XRechnung,
        extension,
        billed_units: None,
    };
    let tasks: Vec<Vec<Task>> = groups
        .iter()
        .map(|group| tasks(group, root, context.rules))
        .collect();
    let candidates = candidates(groups, &tasks, root);
    for element in context.elements() {
        if run.findings.full() {
            return;
        }
        let mut left = candidates[bucket(element.local_name())];
        while left != 0 {
            let index = left.trailing_zeros() as usize;
            left &= left - 1;
            let group = &groups[index];
            if !group.select.matches(element) || group.when.is_some_and(|when| !when(element)) {
                continue;
            }
            for task in &tasks[index] {
                task.run(&mut run, element);
            }
        }
    }
}

/// The groups with tasks that may select an element, per list of its name
/// (see [`bucket`]). Each group is a bit, the lowest for the first one.
fn candidates(groups: &[Group], tasks: &[Vec<Task>], root: Node<'_, '_>) -> [u64; BUCKETS] {
    const {
        assert!(cii::GROUPS.len() <= 64 && ubl::GROUPS.len() <= 64);
    }
    let mut lists = [0; BUCKETS];
    for (index, (group, tasks)) in groups.iter().zip(tasks).enumerate() {
        if tasks.is_empty() {
            continue;
        }
        let bit = 1 << index;
        match group.select {
            Select::Root => lists[bucket(root.local_name())] |= bit,
            // The end of a name does not tell its list.
            Select::Suffix(_) => lists.iter_mut().for_each(|list| *list |= bit),
            Select::Paths(paths) => {
                for path in words(paths) {
                    lists[bucket(local_name(path))] |= bit;
                }
            }
        }
    }
    lists
}

/// The parts one after the other.
fn text(parts: &[&str]) -> String {
    let mut text = String::new();
    for part in parts {
        text.push_str(part);
    }
    text
}

/// The words of a table, separated by one space each.
fn words(table: &'static str) -> impl Iterator<Item = &'static str> {
    table.split(' ')
}

/// The pairs of words of a table.
fn pairs(table: &'static str) -> impl Iterator<Item = (&'static str, &'static str)> {
    let mut words = words(table);
    std::iter::from_fn(move || Some((words.next()?, words.next()?)))
}

/// Where the rule of `kind` with `path` from `element` is broken, with the
/// text of the message before and after its subject; None when it holds.
fn broken<'a, 'input>(
    kind: Kind,
    element: Node<'a, 'input>,
    path: &str,
) -> Option<(Node<'a, 'input>, &'static str, &'static str)> {
    let (node, before, after) = match kind {
        Kind::Absent => (nth(element, path, 0)?, "", " is not used in EN 16931."),
        Kind::AbsentUnless(allowed) => {
            let found = nth(element, path, 0).filter(|_| !allowed(element))?;
            (found, "", " is not allowed here.")
        }
        Kind::AtMostOnce => (nth(element, path, 1)?, "", " may occur only once here."),
        Kind::AtMostOnceWhere(keep) => (
            nth_where(element, path, 1, keep)?,
            "Only one ",
            " of this kind is allowed here.",
        ),
        Kind::ExactlyOnce => {
            let wrong = match nth(element, path, 0) {
                None => element,
                Some(_) => nth(element, path, 1)?,
            };
            (wrong, "", " must occur exactly once here.")
        }
        Kind::Required => match nth(element, path, 0) {
            None => (element, "", " is missing."),
            Some(_) => return None,
        },
        Kind::Same { normalized } => {
            let mut values = element
                .candidates(&mut std::iter::once(local_name(path)))
                .filter(|node| ends_with(*node, path));
            let first = values.next()?.own_text();
            let same = |text: &str| {
                if normalized {
                    text.split_ascii_whitespace()
                        .eq(first.split_ascii_whitespace())
                } else {
                    text == first
                }
            };
            let differing = values.find(|node| !same(&node.own_text()))?;
            (differing, "Every ", " must have the same value.")
        }
    };
    Some((node, before, after))
}

/// True if `node` is an element named by `step`: a qualified name, or a
/// local name in a namespace of the components of CII (`ram`) or UBL (`cac`
/// and `cbc`). Each local name belongs to one of them.
fn is(node: Node<'_, '_>, step: &str) -> bool {
    // Most elements have another local name: compare it before the rest.
    if !step.ends_with(node.local_name()) {
        return false;
    }
    if step.contains(':') {
        return matches(node, step);
    }
    let uri = node.tag_name().namespace();
    node.local_name() == step
        && uri.is_some()
        && ["ram", "cac", "cbc"]
            .into_iter()
            .any(|prefix| uri == namespace(prefix))
}

/// Calls `visit` with each element along `path` from `element` until it
/// returns true; a last step `@name` keeps the elements with that
/// attribute. True if `visit` stopped the walk.
fn each<'a, 'input>(
    element: Node<'a, 'input>,
    path: &str,
    visit: &mut dyn FnMut(Node<'a, 'input>) -> bool,
) -> bool {
    let (step, rest) = match path.split_once('/') {
        Some((step, rest)) => (step, Some(rest)),
        None => (path, None),
    };
    if let Some(name) = step.strip_prefix('@') {
        return attribute(element, name).is_some() && visit(element);
    }
    element
        .children()
        .filter(|child| is(*child, step))
        .any(|child| match rest {
            Some(rest) => each(child, rest, visit),
            None => visit(child),
        })
}

/// The `n`th element (counted from 0) along `path` from `element`.
fn nth<'a, 'input>(element: Node<'a, 'input>, path: &str, n: usize) -> Option<Node<'a, 'input>> {
    nth_where(element, path, n, |_| true)
}

/// The `n`th element (counted from 0) along `path` from `element` that
/// passes the test.
fn nth_where<'a, 'input>(
    element: Node<'a, 'input>,
    path: &str,
    n: usize,
    keep: fn(Node<'_, '_>) -> bool,
) -> Option<Node<'a, 'input>> {
    let mut left = n;
    let mut found = None;
    each(element, path, &mut |node| {
        if !keep(node) {
            return false;
        }
        if left == 0 {
            found = Some(node);
            return true;
        }
        left -= 1;
        false
    });
    found
}

/// True if `element` and its ancestors have the names of the path, from its
/// last name up.
fn ends_with(element: Node<'_, '_>, path: &str) -> bool {
    let mut current = Some(element);
    path.rsplit('/').all(|step| {
        let Some(node) = current else {
            return false;
        };
        current = node.parent();
        is(node, step)
    })
}

/// The value of an attribute without a namespace, as the XML has it.
fn attribute<'a>(element: Node<'a, '_>, name: &str) -> Option<&'a str> {
    element
        .attributes()
        .find(|attribute| attribute.namespace().is_none() && attribute.name() == name)
        .map(|attribute| attribute.value())
}

/// True if a child named `step` has exactly one of the texts, as XPath
/// compares untyped values with strings.
fn has_text(element: Node<'_, '_>, step: &str, texts: &[&str]) -> bool {
    element
        .children()
        .any(|child| is(child, step) && texts.contains(&child.own_text().as_ref()))
}
