//! Pagination invariants, checked on every generated document:
//!
//! 1. Progress: every page holds at least one line or atomic box.
//! 2. Completeness and order: every visible paragraph's lines are placed
//!    exactly once, in order, either as line fragments or inside exactly one
//!    atomic box; leaves appear in document order.
//! 3. No fragment leaves the content box unless it was forced (and the page
//!    records a `ForcedOversize` diagnostic).
//! 4. Widows and orphans hold at every paragraph break, or a diagnostic
//!    explains why not.
//! 5. Forced breaks start a new page; `avoid` breaks keep siblings on one
//!    page unless the first could not move; `break-inside-avoid` boxes stay
//!    on one page or record `KeepTogetherTooTall`.
//! 6. Diagnostics point at existing pages; forced content has one.

use std::collections::{HashMap, HashSet};

use super::super::flow::{EPSILON, Mode};
use super::super::paginate::{FragmentKind, WrapReason};
use super::super::tree::{BoxId, BoxKind, Break};
use super::{Laid, Unit};

type Check = Result<(), String>;

macro_rules! ensure {
    ($condition:expr, $($message:tt)+) => {
        if !$condition {
            return Err(format!($($message)+));
        }
    };
}

pub(super) fn check(laid: &Laid) -> Check {
    let units = laid.units();
    let inside_atomic = inside_atomic(laid, &units);
    progress(laid, &units)?;
    completeness_and_order(laid, &units)?;
    content_box(laid)?;
    widows_and_orphans(laid)?;
    breaks(laid, &units, &inside_atomic)?;
    diagnostics(laid, &units)
}

/// Boxes placed whole and everything inside them: their own flows never
/// fragment.
fn inside_atomic(laid: &Laid, units: &[Unit<'_>]) -> HashSet<BoxId> {
    let mut inside = HashSet::new();
    for unit in units {
        if matches!(unit.fragment.kind, FragmentKind::Atomic { .. }) {
            let mut stack: Vec<BoxId> = vec![unit.fragment.node];
            while let Some(id) = stack.pop() {
                inside.insert(id);
                stack.extend(laid.tree.node(id).children.iter().copied());
            }
        }
    }
    inside
}

/// Visible nodes of a subtree in document pre-order (hidden and absolutely
/// positioned subtrees excluded).
fn preorder(laid: &Laid, root: BoxId, out: &mut Vec<BoxId>) {
    let node = laid.tree.node(root);
    if node.is_hidden() || node.is_out_of_flow() {
        return;
    }
    out.push(root);
    for &child in &node.children {
        preorder(laid, child, out);
    }
}

fn is_leaf(laid: &Laid, id: BoxId) -> bool {
    matches!(laid.tree.node(id).kind, BoxKind::Text(_))
}

fn progress(laid: &Laid, units: &[Unit<'_>]) -> Check {
    for page in 0..laid.page_count() {
        ensure!(
            units.iter().any(|unit| unit.page == page),
            "page {page} holds no content"
        );
    }
    Ok(())
}

fn completeness_and_order(laid: &Laid, units: &[Unit<'_>]) -> Check {
    let mut expected = Vec::new();
    for template in &laid.tree.templates {
        let mut nodes = Vec::new();
        preorder(laid, template.root, &mut nodes);
        expected.extend(nodes.into_iter().filter(|id| is_leaf(laid, *id)));
    }
    let mut seen: Vec<BoxId> = Vec::new();
    let mut seen_set = HashSet::new();
    let mut atomic_cover: HashMap<BoxId, usize> = HashMap::new();
    let mut lines: HashMap<BoxId, Vec<std::ops::Range<usize>>> = HashMap::new();
    for unit in units {
        let node = unit.fragment.node;
        match &unit.fragment.kind {
            FragmentKind::Lines { lines: range, .. } => {
                lines.entry(node).or_default().push(range.clone());
                if seen_set.insert(node) {
                    seen.push(node);
                }
            }
            FragmentKind::Atomic { .. } => {
                let mut covered = Vec::new();
                preorder(laid, node, &mut covered);
                for id in covered.into_iter().filter(|id| is_leaf(laid, *id)) {
                    *atomic_cover.entry(id).or_default() += 1;
                    if seen_set.insert(id) {
                        seen.push(id);
                    }
                }
            }
            FragmentKind::Box { .. } | FragmentKind::Positioned => {}
        }
    }
    ensure!(
        seen == expected,
        "leaves placed out of order or missing: {seen:?} vs {expected:?}"
    );
    for leaf in expected {
        let covered = atomic_cover.get(&leaf).copied().unwrap_or(0);
        let ranges = lines.get(&leaf).map(Vec::as_slice).unwrap_or(&[]);
        let count = laid
            .tree
            .node(leaf)
            .text()
            .map_or(0, |text| text.lines.lines.len());
        if covered > 0 {
            ensure!(
                covered == 1 && ranges.is_empty(),
                "{} placed {covered} times whole and {} times as lines",
                laid.tree.path(leaf),
                ranges.len()
            );
        } else {
            let mut next = 0;
            for range in ranges {
                ensure!(
                    range.start == next && range.end > range.start,
                    "{}: lines {range:?} after line {next}",
                    laid.tree.path(leaf)
                );
                next = range.end;
            }
            ensure!(
                next == count,
                "{}: {next} of {count} lines placed",
                laid.tree.path(leaf)
            );
        }
    }
    Ok(())
}

fn content_box(laid: &Laid) -> Check {
    for (index, page) in laid.pagination.pages.iter().enumerate() {
        let template = &laid.tree.templates[page.template];
        let (top, bottom) = (template.content_top, template.content_bottom);
        let page_forced = laid.pagination.diagnostics.iter().any(|diagnostic| {
            diagnostic.page == index && diagnostic.reason == WrapReason::ForcedOversize
        });
        for fragment in &page.fragments {
            let forced = match fragment.kind {
                FragmentKind::Lines { forced, .. } | FragmentKind::Atomic { forced } => forced,
                FragmentKind::Box { .. } => page_forced,
                FragmentKind::Positioned => true,
            };
            if forced {
                continue;
            }
            ensure!(
                fragment.y >= top - EPSILON && fragment.y + fragment.height <= bottom + EPSILON,
                "{} on page {index} spans {}..{} outside {top}..{bottom}",
                laid.tree.path(fragment.node),
                fragment.y,
                fragment.y + fragment.height
            );
        }
    }
    Ok(())
}

fn widows_and_orphans(laid: &Laid) -> Check {
    for (index, node) in laid.tree.nodes.iter().enumerate() {
        let id = BoxId::from_node(taffy::NodeId::from(index));
        let fragments = laid.line_fragments(id);
        let (widows, orphans) = (
            usize::from(node.breaks.widows),
            usize::from(node.breaks.orphans),
        );
        for pair in fragments.windows(2) {
            let [(before_page, before), (after_page, after)] = pair else {
                continue;
            };
            if before.len() >= orphans && after.len() >= widows {
                continue;
            }
            let explained = laid.pagination.diagnostics.iter().any(|diagnostic| {
                diagnostic.node == id
                    && (diagnostic.page == *before_page || diagnostic.page == *after_page)
                    && matches!(
                        diagnostic.reason,
                        WrapReason::WidowsOrphans | WrapReason::ForcedOversize
                    )
            });
            ensure!(
                explained,
                "{}: break after {before:?} leaves {} and {} lines (orphans {orphans}, widows {widows})",
                laid.tree.path(id),
                before.len(),
                after.len()
            );
        }
    }
    Ok(())
}

fn breaks(laid: &Laid, units: &[Unit<'_>], inside_atomic: &HashSet<BoxId>) -> Check {
    let first_unit = |id: BoxId| {
        units
            .iter()
            .find(|unit| laid.contains(id, unit.fragment.node))
            .copied()
    };
    let last_unit = |id: BoxId| {
        units
            .iter()
            .rev()
            .find(|unit| laid.contains(id, unit.fragment.node))
            .copied()
    };
    for (index, node) in laid.tree.nodes.iter().enumerate() {
        let id = BoxId::from_node(taffy::NodeId::from(index));
        if inside_atomic.contains(&id) || node.is_hidden() {
            continue;
        }
        if node.breaks.avoid_inside && node.flow.mode != Mode::Atomic {
            let pages = laid.pages_of(id);
            ensure!(
                pages.len() <= 1
                    || laid.has_diagnostic(id, WrapReason::KeepTogetherTooTall)
                    || has_forced_break_inside(laid, id),
                "{} has break-inside-avoid but spans pages {pages:?}",
                laid.tree.path(id)
            );
        }
        let Mode::Children(children) = &node.flow.mode else {
            continue;
        };
        for pair in children.windows(2) {
            let [previous, next] = *pair else {
                continue;
            };
            let between = laid
                .tree
                .node(previous)
                .flow
                .break_after
                .max(laid.tree.node(next).flow.break_before);
            let (Some(previous_first), Some(previous_last), Some(next_first)) =
                (first_unit(previous), last_unit(previous), first_unit(next))
            else {
                return Err(format!(
                    "{} or its next sibling placed nothing",
                    laid.tree.path(previous)
                ));
            };
            match between {
                Break::Page => ensure!(
                    next_first.order == 0,
                    "forced break before {} but it starts at unit {} of page {}",
                    laid.tree.path(next),
                    next_first.order,
                    next_first.page
                ),
                Break::Avoid => ensure!(
                    previous_last.page == next_first.page
                        || previous_first.order == 0
                        || previous_first.page != previous_last.page,
                    "{} keeps with {} but they are on pages {} and {}",
                    laid.tree.path(previous),
                    laid.tree.path(next),
                    previous_last.page,
                    next_first.page
                ),
                Break::Auto => {}
            }
        }
    }
    Ok(())
}

/// Whether a forced break separates two boxes inside `id`; forced breaks
/// win over `break-inside: avoid`.
fn has_forced_break_inside(laid: &Laid, id: BoxId) -> bool {
    let node = laid.tree.node(id);
    let Mode::Children(children) = &node.flow.mode else {
        return false;
    };
    children.windows(2).any(|pair| {
        let [previous, next] = *pair else {
            return false;
        };
        laid.tree
            .node(previous)
            .flow
            .break_after
            .max(laid.tree.node(next).flow.break_before)
            == Break::Page
    }) || children
        .iter()
        .any(|child| has_forced_break_inside(laid, *child))
}

fn diagnostics(laid: &Laid, units: &[Unit<'_>]) -> Check {
    for diagnostic in &laid.pagination.diagnostics {
        ensure!(
            diagnostic.page < laid.page_count(),
            "diagnostic {diagnostic:?} beyond the last page"
        );
    }
    for unit in units {
        let forced = matches!(
            unit.fragment.kind,
            FragmentKind::Lines { forced: true, .. } | FragmentKind::Atomic { forced: true }
        );
        if forced {
            ensure!(
                laid.pagination.diagnostics.iter().any(|diagnostic| {
                    diagnostic.page == unit.page && diagnostic.reason == WrapReason::ForcedOversize
                }),
                "forced {} on page {} without a diagnostic",
                laid.tree.path(unit.fragment.node),
                unit.page
            );
        }
    }
    Ok(())
}
