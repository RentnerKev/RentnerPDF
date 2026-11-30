//! Invariant checks shared by the scenario and property tests.

use std::collections::HashMap;

use pagination_spike::paginate::{ORPHANS, WIDOWS};
use pagination_spike::{Content, Document, FlexContent, ItemId, Layout, PlacedKind, text};

const EPSILON: f32 = 0.05;

/// Lines fragments of one item: (page index, first line, lines, forced).
type LineFragments = Vec<(usize, usize, Vec<String>, bool)>;

#[allow(dead_code, reason = "used by the scenario tests only")]
/// Text of exactly `lines` body lines at A4 content width (19 four-letter words per line).
pub fn lines_text(lines: usize) -> String {
    vec!["aaaa"; lines * 19].join(" ")
}

enum Expect {
    Lines {
        lines: Option<Vec<String>>,
    },
    Image,
    Table {
        rows: Vec<(ItemId, i64)>,
        running: bool,
    },
}

fn collect(content: &[Content], width: f32, out: &mut Vec<(ItemId, Expect)>) {
    for item in content {
        match item {
            Content::Paragraph {
                id,
                text: value,
                style,
            }
            | Content::Heading {
                id,
                text: value,
                style,
            } => {
                out.push((
                    *id,
                    Expect::Lines {
                        lines: Some(text::wrap(value, style.font_size, width)),
                    },
                ));
            }
            Content::Image { id, .. } => out.push((*id, Expect::Image)),
            Content::Keep { children, .. } | Content::Block { children, .. } => {
                collect(children, width, out)
            }
            Content::FlexRow { children, .. } => {
                for child in children {
                    match &child.content {
                        FlexContent::Text {
                            id, text: value, ..
                        } => {
                            if value.split_whitespace().next().is_some() {
                                out.push((*id, Expect::Lines { lines: None }));
                            } else {
                                out.push((
                                    *id,
                                    Expect::Lines {
                                        lines: Some(Vec::new()),
                                    },
                                ));
                            }
                        }
                        FlexContent::Image { id, .. } => out.push((*id, Expect::Image)),
                    }
                }
            }
            Content::Table(table) => out.push((
                table.id,
                Expect::Table {
                    rows: table
                        .rows
                        .iter()
                        .map(|row| (row.id, row.amount_cents))
                        .collect(),
                    running: table.running_totals,
                },
            )),
            Content::PageBreak => {}
        }
    }
}

/// Checks progress, bounds, completeness, order, running totals and widows/orphans.
pub fn check(document: &Document, layout: &Layout) -> Result<(), String> {
    let spec = document.page;
    let top = spec.content_top();
    let bottom = top + spec.content_height();
    let body_pages: Vec<_> = layout
        .pages
        .iter()
        .map(|page| {
            page.fragments
                .iter()
                .filter(|fragment| fragment.kind.is_body())
                .collect::<Vec<_>>()
        })
        .collect();
    if layout.pages.len() > 1 && body_pages.iter().any(Vec::is_empty) {
        return Err("a page has no body content".into());
    }
    let total = layout.pages.len();
    for page in &layout.pages {
        let footer = page
            .fragments
            .iter()
            .find_map(|fragment| match &fragment.kind {
                PlacedKind::PageFooter { text } => Some(text.clone()),
                _ => None,
            });
        if footer != Some(format!("Page {} of {total}", page.number)) {
            return Err(format!("wrong footer on page {}", page.number));
        }
    }
    let mut lines_by_item: HashMap<ItemId, LineFragments> = HashMap::new();
    let mut images: HashMap<ItemId, usize> = HashMap::new();
    let mut rows: HashMap<ItemId, Vec<(usize, ItemId)>> = HashMap::new();
    let mut first_seen: HashMap<ItemId, (usize, f32)> = HashMap::new();
    for (page_index, fragments) in body_pages.iter().enumerate() {
        let mut headers_seen: Vec<ItemId> = Vec::new();
        for fragment in fragments {
            if !fragment.kind.is_forced()
                && (fragment.y < top - EPSILON || fragment.y + fragment.height > bottom + EPSILON)
            {
                return Err(format!(
                    "fragment out of bounds on page {}: {:?}",
                    page_index + 1,
                    fragment
                ));
            }
            let position = (page_index, fragment.y);
            match &fragment.kind {
                PlacedKind::Lines {
                    item,
                    first_line,
                    lines,
                    forced,
                    ..
                } => {
                    first_seen.entry(*item).or_insert(position);
                    lines_by_item.entry(*item).or_default().push((
                        page_index,
                        *first_line,
                        lines.clone(),
                        *forced,
                    ));
                }
                PlacedKind::Image { item, .. } => {
                    first_seen.entry(*item).or_insert(position);
                    *images.entry(*item).or_default() += 1;
                }
                PlacedKind::TableHeader { table, .. } => {
                    first_seen.entry(*table).or_insert(position);
                    headers_seen.push(*table);
                }
                PlacedKind::TableRow { table, row, .. } => {
                    if !headers_seen.contains(table) {
                        return Err(format!(
                            "table {table} row without header on page {}",
                            page_index + 1
                        ));
                    }
                    rows.entry(*table).or_default().push((page_index, *row));
                }
                _ => {}
            }
        }
    }
    let mut expected = Vec::new();
    collect(&document.body, spec.content_width(), &mut expected);
    let mut last_position: (usize, f32) = (0, f32::MIN);
    for (id, expect) in &expected {
        match expect {
            Expect::Lines { lines } => {
                let fragments = lines_by_item.get(id).cloned().unwrap_or_default();
                let placed: Vec<String> = fragments
                    .iter()
                    .flat_map(|(_, _, lines, _)| lines.clone())
                    .collect();
                match lines {
                    Some(expected_lines) if &placed != expected_lines => {
                        return Err(format!(
                            "item {id}: lines placed {} expected {}",
                            placed.len(),
                            expected_lines.len()
                        ));
                    }
                    None if fragments.len() != 1 => {
                        return Err(format!(
                            "flex text {id} split into {} fragments",
                            fragments.len()
                        ));
                    }
                    _ => {}
                }
                let mut next = 0;
                for (_, first, lines, _) in &fragments {
                    if *first != next {
                        return Err(format!("item {id}: line continuity broken"));
                    }
                    next += lines.len();
                }
                let total_lines = placed.len();
                if fragments.len() > 1 && total_lines >= ORPHANS + WIDOWS {
                    for (index, (_, _, lines, forced)) in fragments.iter().enumerate() {
                        let minimum = if index + 1 == fragments.len() {
                            WIDOWS
                        } else {
                            ORPHANS
                        };
                        if !forced && lines.len() < minimum {
                            return Err(format!(
                                "item {id}: fragment with {} lines violates widows/orphans",
                                lines.len()
                            ));
                        }
                    }
                }
            }
            Expect::Image => {
                if images.get(id) != Some(&1) {
                    return Err(format!("image {id} placed {:?} times", images.get(id)));
                }
            }
            Expect::Table {
                rows: expected_rows,
                running,
            } => {
                let placed: Vec<ItemId> = rows
                    .get(id)
                    .map(|rows| rows.iter().map(|(_, row)| *row).collect())
                    .unwrap_or_default();
                let wanted: Vec<ItemId> = expected_rows.iter().map(|(row, _)| *row).collect();
                if placed != wanted {
                    return Err(format!(
                        "table {id}: rows placed {} expected {}",
                        placed.len(),
                        wanted.len()
                    ));
                }
                if *running {
                    check_running_totals(
                        *id,
                        expected_rows,
                        rows.get(id).map(Vec::as_slice).unwrap_or(&[]),
                        layout,
                    )?;
                }
            }
        }
        if let Some(position) = first_seen.get(id) {
            if position.0 < last_position.0
                || (position.0 == last_position.0 && position.1 + EPSILON < last_position.1)
            {
                return Err(format!("item {id} appears before an earlier item"));
            }
            last_position = *position;
        }
    }
    Ok(())
}

fn check_running_totals(
    table: ItemId,
    expected_rows: &[(ItemId, i64)],
    placed: &[(usize, ItemId)],
    layout: &Layout,
) -> Result<(), String> {
    let amounts: HashMap<ItemId, i64> = expected_rows.iter().copied().collect();
    let mut previous_carried: Option<i64> = None;
    for (page_index, page) in layout.pages.iter().enumerate() {
        let sum_until_here: i64 = placed
            .iter()
            .filter(|(page, _)| *page <= page_index)
            .map(|(_, row)| amounts[row])
            .sum();
        for fragment in &page.fragments {
            match fragment.kind {
                PlacedKind::BroughtForward { table: t, cents } if t == table => {
                    if Some(cents) != previous_carried {
                        return Err(format!(
                            "table {table}: brought forward {cents} != carried {previous_carried:?}"
                        ));
                    }
                }
                PlacedKind::CarriedForward { table: t, cents } if t == table => {
                    if cents != sum_until_here {
                        return Err(format!(
                            "table {table}: carried {cents} != sum {sum_until_here}"
                        ));
                    }
                    previous_carried = Some(cents);
                }
                _ => {}
            }
        }
    }
    Ok(())
}
