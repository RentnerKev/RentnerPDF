//! Pagination invariants, checked on every generated document:
//!
//! 1. Progress: every page holds at least one line or atomic box, except
//!    single blank pages before a page with content.
//! 2. Completeness and order: every visible paragraph's lines are placed
//!    exactly once, in order, either as line fragments or inside exactly one
//!    atomic box; leaves appear in document order.
//! 3. No fragment leaves the content box unless it was forced (and the page
//!    records a `ForcedOversize` diagnostic).
//! 4. Widows and orphans hold at every paragraph break, or a diagnostic
//!    explains why not.
//! 5. Forced breaks start a new page, of the side they ask for, also between
//!    page templates; `avoid` breaks keep siblings on one
//!    page unless the first could not move; `break-inside-avoid` boxes stay
//!    on one page or record `KeepTogetherTooTall`.
//! 6. Diagnostics point at existing pages; forced content has one.
//! 7. Tables: every visible body row is placed once and in order on
//!    consecutive pages (not counting blank ones); header rows open every table page (the first only
//!    without `repeatHeader`), footer rows close every page (the last only
//!    without `repeatFooter`); hidden rows are never placed; forced and
//!    avoided breaks between row blocks hold; the carried-forward row of a
//!    page shows the running sum of all visible body rows so far, and the
//!    brought-forward row the previous page's carried-forward sums.
//! 8. Text boxes are as tall as their lines at their final width, so
//!    pagination and painting agree with the continuous layout.
//! 9. Page templates: every page shows the header, footer and letterhead
//!    its place selects (first, odd/even, last page of its template; a
//!    blank page is neither the first nor the last); page numbers count up by one from 1 or a template's `numbering.start`; the
//!    page counts are the document's and the template's; the first and
//!    last marker values of every page are those of the content that
//!    starts on it, and a page without one carries the last value before.
//!
//! In columns, 1 to 6 hold as well; `avoid` breaks, widows, orphans and tables
//! are only checked between pages.

use std::collections::{HashMap, HashSet};

use super::super::flow::{EPSILON, Mode};
use super::super::paginate::{FragmentKind, WrapReason};
use super::super::table::{TableBox, TableFlow};
use super::super::template::Place;
use super::super::tree::{BoxId, BoxKind, Break};
use super::{Laid, Unit};
use crate::table::Section;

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
    tables(laid, &inside_atomic)?;
    diagnostics(laid, &units)?;
    text_boxes(laid)?;
    templates(laid)?;
    markers(laid)
}

fn templates(laid: &Laid) -> Check {
    let pages = &laid.pagination.pages;
    ensure!(
        laid.facts.pages.len() == pages.len() && laid.facts.total() == pages.len(),
        "{} facts for {} pages",
        laid.facts.pages.len(),
        pages.len()
    );
    let mut previous = 0;
    for (index, page) in pages.iter().enumerate() {
        let template = &laid.tree.templates[page.template];
        let first = index == 0 || pages[index - 1].template != page.template;
        let last = !is_blank(laid, index)
            && pages
                .get(next_page(laid, index))
                .is_none_or(|next| next.template != page.template);
        let place = Place {
            first,
            last,
            odd: index.is_multiple_of(2),
        };
        let expected = template.variants.look(place);
        ensure!(
            page.look == expected,
            "page {index} shows {:?}, its place {place:?} selects {expected:?}",
            page.look
        );
        let facts = &laid.facts.pages[index];
        let number = match template.numbering.start {
            Some(start) if first => u64::from(start),
            _ => previous + 1,
        };
        ensure!(
            facts.number == number,
            "page {index} has number {}, expected {number}",
            facts.number
        );
        previous = number;
        if first && index > 0 {
            let root = |template: usize| &laid.tree.node(laid.tree.templates[template].root).flow;
            let rule = root(page.template - 1)
                .break_after
                .join(root(page.template).break_before);
            ensure!(
                rule.allows_page(place.odd),
                "page {index} starts a template after a break to {rule:?}"
            );
        }
        let section = pages
            .iter()
            .filter(|other| other.template == page.template)
            .count();
        ensure!(
            facts.section_pages == section,
            "page {index}: {} section pages, the template has {section}",
            facts.section_pages
        );
    }
    Ok(())
}

fn markers(laid: &Laid) -> Check {
    // Marker values set by each text and the page it starts on: the page
    // of its first line, or of the atomic box it is painted with.
    let units = laid.units();
    let mut set: Vec<(usize, BoxId, usize, &str)> = Vec::new();
    for index in 0..laid.tree.nodes.len() {
        let id = BoxId::from_index(index);
        let Some(markers) = laid.tree.node(id).markers() else {
            continue;
        };
        let Some(page) = units
            .iter()
            .find(|unit| laid.contains(unit.fragment.node, id))
            .map(|unit| unit.page)
        else {
            continue;
        };
        for (name, value) in markers.iter() {
            set.push((page, id, *name, value));
        }
    }
    for name in 0..laid.tree.marker_names.len() {
        let mut entry: Option<&str> = None;
        for (index, facts) in laid.facts.pages.iter().enumerate() {
            let values = &facts.markers[name];
            let on_page: Vec<&str> = set
                .iter()
                .filter(|(page, _, marker, _)| *page == index && *marker == name)
                .map(|(_, _, _, value)| *value)
                .collect();
            ensure!(
                values.entry.as_deref() == entry,
                "page {index}: marker {name} enters as {:?}, expected {entry:?}",
                values.entry
            );
            ensure!(
                values.first.as_deref() == on_page.first().copied()
                    && values.last.as_deref() == on_page.last().copied(),
                "page {index}: marker {name} first/last {:?}/{:?}, the content sets {on_page:?}",
                values.first,
                values.last
            );
            if let Some(last) = on_page.last() {
                entry = Some(last);
            }
        }
    }
    Ok(())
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

/// Leaves of table header and footer rows: they may repeat, so `tables`
/// checks them instead of `completeness_and_order`.
fn repeating_leaves(laid: &Laid) -> HashSet<BoxId> {
    let mut leaves = HashSet::new();
    for node in &laid.tree.nodes {
        let Some(table) = node.table() else {
            continue;
        };
        for row in table.rows.iter().filter(|row| row.section != Section::Body) {
            let mut nodes = Vec::new();
            preorder(laid, row.id, &mut nodes);
            leaves.extend(nodes.into_iter().filter(|id| is_leaf(laid, *id)));
        }
    }
    leaves
}

/// Whether a page was only added to reach a left or right page.
fn is_blank(laid: &Laid, page: usize) -> bool {
    laid.pagination
        .pages
        .get(page)
        .is_some_and(|page| page.fragments.is_empty())
}

/// The page on which content goes on after `page`.
fn next_page(laid: &Laid, page: usize) -> usize {
    if is_blank(laid, page + 1) {
        page + 2
    } else {
        page + 1
    }
}

fn progress(laid: &Laid, units: &[Unit<'_>]) -> Check {
    for page in 0..laid.page_count() {
        let has_content = |page| units.iter().any(|unit| unit.page == page);
        ensure!(
            has_content(page)
                || (is_blank(laid, page)
                    && page > 0
                    && has_content(page - 1)
                    && has_content(page + 1)),
            "page {page} holds no content"
        );
    }
    Ok(())
}

fn completeness_and_order(laid: &Laid, units: &[Unit<'_>]) -> Check {
    let repeating = repeating_leaves(laid);
    let leaf = |id: BoxId| is_leaf(laid, id) && !repeating.contains(&id);
    let mut expected = Vec::new();
    for template in &laid.tree.templates {
        let mut nodes = Vec::new();
        preorder(laid, template.root, &mut nodes);
        expected.extend(nodes.into_iter().filter(|id| leaf(*id)));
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
                for id in covered.into_iter().filter(|id| leaf(*id)) {
                    *atomic_cover.entry(id).or_default() += 1;
                    if seen_set.insert(id) {
                        seen.push(id);
                    }
                }
            }
            FragmentKind::Box { .. }
            | FragmentKind::Positioned
            | FragmentKind::Totals { .. }
            | FragmentKind::TableLines(_) => {}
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
            .text(leaf)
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
        let (top, bottom) = (page.area.top, page.area.bottom);
        let page_forced = laid.pagination.diagnostics.iter().any(|diagnostic| {
            diagnostic.page == index && diagnostic.reason == WrapReason::ForcedOversize
        });
        for fragment in &page.fragments {
            let forced = match fragment.kind {
                FragmentKind::Lines { forced, .. } | FragmentKind::Atomic { forced } => forced,
                FragmentKind::Box { .. }
                | FragmentKind::Totals { .. }
                | FragmentKind::TableLines(_) => page_forced,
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
        let id = BoxId::from_index(index);
        let fragments = laid.line_fragments(id);
        let (widows, orphans) = (
            usize::from(node.breaks.widows),
            usize::from(node.breaks.orphans),
        );
        // Lines that go on in the next column stay on their page: a column can
        // be too short for all of them, so all columns of a page count.
        let on_page = |page: usize| {
            let lines = fragments.iter().filter(|(other, _)| *other == page);
            lines.map(|(_, lines)| lines.len()).sum::<usize>()
        };
        for pair in fragments.windows(2) {
            let [(before_page, before), (after_page, after)] = pair else {
                continue;
            };
            if on_page(*before_page) >= orphans && on_page(*after_page) >= widows {
                continue;
            }
            if before_page == after_page {
                // The next column.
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
        let id = BoxId::from_index(index);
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
                .join(laid.tree.node(next).flow.break_before);
            let (Some(previous_first), Some(previous_last), Some(next_first)) =
                (first_unit(previous), last_unit(previous), first_unit(next))
            else {
                return Err(format!(
                    "{} or its next sibling placed nothing",
                    laid.tree.path(previous)
                ));
            };
            match between {
                Break::Page | Break::Left | Break::Right => ensure!(
                    next_first.order == 0 && between.allows_page(next_first.page.is_multiple_of(2)),
                    "break to {between:?} before {} but it starts at unit {} of page {}",
                    laid.tree.path(next),
                    next_first.order,
                    next_first.page
                ),
                Break::Avoid => ensure!(
                    previous_last.page == next_first.page
                        || in_columns(laid, id)
                        || previous_first.order == 0
                        || previous_first.page != previous_last.page,
                    "{} keeps with {} but they are on pages {} and {}",
                    laid.tree.path(previous),
                    laid.tree.path(next),
                    previous_last.page,
                    next_first.page
                ),
                Break::Auto | Break::Column => {}
            }
        }
    }
    Ok(())
}

/// Whether box `id` has columns or is in one.
fn in_columns(laid: &Laid, id: BoxId) -> bool {
    let mut current = Some(id);
    while let Some(id) = current {
        let node = laid.tree.node(id);
        if node.columns().is_some() {
            return true;
        }
        current = node.parent;
    }
    false
}

/// Whether a forced break separates two boxes inside `id`; forced breaks
/// win over `break-inside: avoid`.
fn has_forced_break_inside(laid: &Laid, id: BoxId) -> bool {
    let node = laid.tree.node(id);
    if let Mode::Table(table) = &node.flow.mode {
        return table.body.windows(2).any(|pair| {
            let [before, after] = pair else {
                return false;
            };
            before.break_after.join(after.break_before).is_forced()
        });
    }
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
            .join(laid.tree.node(next).flow.break_before)
            .is_forced()
    }) || children
        .iter()
        .any(|child| has_forced_break_inside(laid, *child))
}

/// Whether `row` is hidden; a hidden row has no fragments (`positions`).
fn hidden_row(laid: &Laid, row: BoxId, positions: &[(usize, f32)]) -> Result<bool, String> {
    if !laid.tree.node(row).is_hidden() {
        return Ok(false);
    }
    ensure!(
        positions.is_empty(),
        "hidden {} placed on pages {:?}",
        laid.tree.path(row),
        positions.iter().map(|(page, _)| page).collect::<Vec<_>>()
    );
    Ok(true)
}

/// Where a row's fragments are: (page, y) in placement order.
fn row_positions(laid: &Laid, row: BoxId) -> Vec<(usize, f32)> {
    let mut positions = Vec::new();
    for (page, fragments) in laid.pagination.pages.iter().enumerate() {
        for fragment in &fragments.fragments {
            if fragment.node == row && matches!(fragment.kind, FragmentKind::Box { .. }) {
                positions.push((page, fragment.y));
            }
        }
    }
    positions
}

fn tables(laid: &Laid, inside_atomic: &HashSet<BoxId>) -> Check {
    for (index, node) in laid.tree.nodes.iter().enumerate() {
        let id = BoxId::from_index(index);
        let (Some(table), Mode::Table(flow)) = (node.table(), &node.flow.mode) else {
            continue;
        };
        if inside_atomic.contains(&id) || node.is_hidden() || flow.body.is_empty() {
            continue;
        }
        if in_columns(laid, id) {
            // Header and footer rows repeat in every column.
            continue;
        }
        table_rows(laid, table, flow, id)?;
    }
    Ok(())
}

fn table_rows(laid: &Laid, table: &TableBox, flow: &TableFlow, id: BoxId) -> Check {
    let path = laid.tree.path(id);
    // Body rows: once each, in order, on consecutive pages.
    let mut body_pages: Vec<usize> = Vec::new();
    let mut previous = (0, f32::MIN);
    let mut body_extent: HashMap<usize, (f32, f32)> = HashMap::new();
    for row in table.rows.iter().filter(|row| row.section == Section::Body) {
        let positions = row_positions(laid, row.id);
        if hidden_row(laid, row.id, &positions)? {
            continue;
        }
        // Once, or in parts on consecutive pages where rows split.
        let consecutive = positions
            .windows(2)
            .all(|pair| pair[1].0 == next_page(laid, pair[0].0));
        ensure!(
            positions.len() == 1 || (positions.len() > 1 && table.split_rows && consecutive),
            "{} placed {} times on pages {:?}",
            laid.tree.path(row.id),
            positions.len(),
            positions.iter().map(|(page, _)| page).collect::<Vec<_>>()
        );
        for (index, &(page, y)) in positions.iter().enumerate() {
            ensure!(
                page > previous.0 || (page == previous.0 && y >= previous.1),
                "{} placed before the row above it",
                laid.tree.path(row.id)
            );
            // A continued part opens the page's body rows.
            ensure!(
                index == 0 || !body_extent.contains_key(&page),
                "{} continues below other rows on page {page}",
                laid.tree.path(row.id)
            );
            previous = (page, y);
            if body_pages.last() != Some(&page) {
                body_pages.push(page);
            }
            let extent = body_extent.entry(page).or_insert((f32::MAX, f32::MIN));
            extent.0 = extent.0.min(y);
            extent.1 = extent.1.max(y);
        }
    }
    let (Some(&first), Some(&last)) = (body_pages.first(), body_pages.last()) else {
        return Ok(());
    };
    ensure!(
        body_pages
            == (first..=last)
                .filter(|&page| !is_blank(laid, page))
                .collect::<Vec<_>>(),
        "{path}: body rows on pages {body_pages:?}"
    );
    // Header and footer rows.
    for row in table.rows.iter().filter(|row| row.section != Section::Body) {
        let positions = row_positions(laid, row.id);
        if hidden_row(laid, row.id, &positions)? {
            continue;
        }
        let pages: Vec<usize> = positions.iter().map(|(page, _)| *page).collect();
        let expected: Vec<usize> = match (row.section, flow.repeat_header, flow.repeat_footer) {
            (Section::Header, true, _) | (Section::Footer, _, true) => body_pages.clone(),
            (Section::Header, false, _) => vec![first],
            _ => vec![last],
        };
        ensure!(
            pages == expected,
            "{}: {:?} row on pages {pages:?}, expected {expected:?}",
            laid.tree.path(row.id),
            row.section
        );
        for (page, y) in positions {
            let Some(&(top, bottom)) = body_extent.get(&page) else {
                continue;
            };
            let in_place = match row.section {
                Section::Header => y < top + EPSILON,
                _ => y > bottom - EPSILON,
            };
            ensure!(
                in_place,
                "{} at {y} on page {page}, body rows at {top}..{bottom}",
                laid.tree.path(row.id)
            );
        }
    }
    // Breaks between row blocks, where their first visible rows are.
    let block_page = |block: &super::super::table::RowBlock| {
        table
            .rows
            .get(block.rows.clone())?
            .iter()
            .find(|row| !laid.tree.node(row.id).is_hidden())
            .and_then(|row| row_positions(laid, row.id).first().map(|(page, _)| *page))
    };
    for (index, pair) in flow.body.windows(2).enumerate() {
        let [before, after] = pair else {
            continue;
        };
        let (Some(before_page), Some(after_page)) = (block_page(before), block_page(after)) else {
            continue;
        };
        // The block opens its page, so moving it gains nothing.
        let opens_page = index
            .checked_sub(1)
            .and_then(|previous| flow.body.get(previous))
            .and_then(block_page)
            .is_none_or(|page| page != before_page);
        let between = before.break_after.join(after.break_before);
        match between {
            Break::Page | Break::Left | Break::Right => ensure!(
                after_page > before_page && between.allows_page(after_page.is_multiple_of(2)),
                "{path}: forced break between row blocks {index} and {} on page {after_page}",
                index + 1
            ),
            Break::Avoid => ensure!(
                after_page == before_page
                    || opens_page
                    || laid.has_diagnostic(
                        table.rows[after.rows.start].id,
                        WrapReason::ForcedOversize
                    ),
                "{path}: row blocks {index} and {} keep together but are on pages {before_page} and {after_page}",
                index + 1
            ),
            Break::Auto | Break::Column => {}
        }
    }
    totals(laid, table, &body_pages, &path)
}

/// Carried-forward rows equal the running sum, brought-forward rows the
/// previous carried-forward row.
fn totals(laid: &Laid, table: &TableBox, body_pages: &[usize], path: &str) -> Check {
    let Some(totals) = &table.totals else {
        return Ok(());
    };
    let columns = table.columns.len();
    let mut running = vec![0_i128; columns];
    let mut after_page: HashMap<usize, Vec<i128>> = HashMap::new();
    // Hidden rows and cells add nothing.
    let visible = |id: BoxId| !laid.tree.node(id).is_hidden();
    for row in table
        .rows
        .iter()
        .filter(|row| row.section == Section::Body && visible(row.id))
    {
        let page = row_positions(laid, row.id)[0].0;
        for cell in table.row_cells(row).iter().filter(|cell| visible(cell.id)) {
            if let (Some(value), Some(true)) = (cell.value, totals.sum.get(cell.place.col)) {
                running[cell.place.col] += i128::from(value);
            }
        }
        after_page.insert(page, running.clone());
    }
    let fragments = |row: BoxId| -> Vec<(usize, Vec<i128>)> {
        let mut found = Vec::new();
        for (page, fragments) in laid.pagination.pages.iter().enumerate() {
            for fragment in &fragments.fragments {
                if let FragmentKind::Totals { sums, .. } = &fragment.kind
                    && fragment.node == row
                {
                    found.push((page, sums.to_vec()));
                }
            }
        }
        found
    };
    let summed = |sums: &[i128]| -> Vec<i128> {
        (0..columns)
            .filter(|&col| totals.sum.get(col) == Some(&true))
            .map(|col| sums.get(col).copied().unwrap_or(0))
            .collect()
    };
    let carried = fragments(totals.carried.id);
    let brought = fragments(totals.brought.id);
    let continued = body_pages.split_last().map_or(&[][..], |(_, rest)| rest);
    ensure!(
        carried.iter().map(|(page, _)| *page).collect::<Vec<_>>() == continued,
        "{path}: carried-forward rows on pages {:?}, the table continues from {continued:?}",
        carried.iter().map(|(page, _)| page).collect::<Vec<_>>()
    );
    ensure!(
        brought.len() == continued.len(),
        "{path}: {} brought-forward rows for {} page breaks",
        brought.len(),
        continued.len()
    );
    for ((page, sums), (brought_page, next_sums)) in carried.iter().zip(&brought) {
        let expected = after_page
            .get(page)
            .map(|sums| summed(sums))
            .unwrap_or_default();
        ensure!(
            summed(sums) == expected,
            "{path}: carried forward {:?} on page {page}, running sum {expected:?}",
            summed(sums)
        );
        ensure!(
            *brought_page == next_page(laid, *page) && summed(next_sums) == summed(sums),
            "{path}: brought forward {:?} on page {brought_page} after {:?} carried on page {page}",
            summed(next_sums),
            summed(sums)
        );
    }
    Ok(())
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

fn text_boxes(laid: &Laid) -> Check {
    for template in &laid.tree.templates {
        let mut nodes = Vec::new();
        preorder(laid, template.root, &mut nodes);
        for id in nodes {
            let node = laid.tree.node(id);
            let (Some(leaf), Mode::Lines) = (laid.tree.text(id), &node.flow.mode) else {
                continue;
            };
            let layout = &node.layout;
            let needed =
                node.flow.head + leaf.lines.height + layout.padding.bottom + layout.border.bottom;
            if needed > layout.size.height + EPSILON {
                return Err(format!(
                    "{} is {} tall but its lines need {needed}",
                    laid.tree.path(id),
                    layout.size.height
                ));
            }
        }
    }
    Ok(())
}
