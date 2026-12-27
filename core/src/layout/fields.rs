//! Placeholders (D-10): page numbers, page counts and running markers in
//! text, filled in once the pages are known.
//!
//! Text with placeholders is shaped with estimated values before layout
//! (the first page number of its template, the number of templates, the
//! first value of the marker in the document). After pagination, every
//! page's facts are known: its number, the page counts and the markers set
//! on it. Headers and footers are laid out per page with their page's
//! values; body text takes the values of the page it starts on, and a
//! changed value lays the document out again (bounded, see `layout`).

use std::collections::HashMap;
use std::sync::Arc;

use super::paginate::{FragmentKind, Pagination};
use super::placements::{painted_children, reference_pages};
use super::tree::{BoxId, BoxKind, BoxTree};
use crate::error::{Error, ErrorCode};
use crate::ir::{MarkerSelect, PageNumberFormat, PageScope};

/// A piece of text with placeholders, with marker names as indices into
/// [`BoxTree::marker_names`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Segment {
    Text(String),
    /// The page's number; `None` takes its template's numbering format.
    PageNumber(Option<PageNumberFormat>),
    PageReference(String, Option<PageNumberFormat>, Option<String>),
    TotalPages(PageScope, PageNumberFormat),
    Marker(usize, MarkerSelect),
}

/// The placeholders of a text leaf and the text it is shaped with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct FieldText {
    pub(super) segments: Box<[Segment]>,
    /// The page template of the text, for its numbering and section count.
    pub(super) template: usize,
    pub(super) inline: bool,
    pub(super) current: ResolvedText,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ResolvedText {
    pub(super) text: String,
    /// Byte offsets after each segment, recorded for inline paragraphs.
    pub(super) ends: Option<Vec<usize>>,
}

impl ResolvedText {
    pub(super) fn inline_literals(segments: &[Segment], limit: usize) -> Result<Self, Error> {
        let mut text = String::new();
        let mut ends = Vec::with_capacity(segments.len());
        for segment in segments {
            let Segment::Text(literal) = segment else {
                return Err(Error::new(
                    ErrorCode::Internal,
                    "expected literal inline text",
                ));
            };
            push_field(&mut text, literal, limit)?;
            ends.push(text.len());
        }
        Ok(Self {
            text,
            ends: Some(ends),
        })
    }
}

/// What placeholders show on one page.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PageFacts {
    pub(super) number: u64,
    pub(super) format: PageNumberFormat,
    pub(super) template: usize,
    /// Pages of the page's template.
    pub(super) section_pages: usize,
    /// Per marker name.
    pub(super) markers: Vec<MarkerValues>,
}

/// The values of one marker on one page; `None` is empty.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct MarkerValues {
    /// In effect where the page starts: the last value set before it.
    pub(super) entry: Option<Arc<str>>,
    pub(super) first: Option<Arc<str>>,
    pub(super) last: Option<Arc<str>>,
    /// The first value, if it is set before any content of the page.
    pub(super) start: Option<Arc<str>>,
}

impl MarkerValues {
    fn select(&self, select: MarkerSelect) -> &str {
        let value = match select {
            MarkerSelect::First => self.first.as_ref().or(self.entry.as_ref()),
            MarkerSelect::Last => self.last.as_ref().or(self.entry.as_ref()),
            MarkerSelect::Start => self.start.as_ref().or(self.entry.as_ref()),
            MarkerSelect::FirstExcept => match self.first {
                Some(_) => None,
                None => self.entry.as_ref(),
            },
        };
        value.map_or("", AsRef::as_ref)
    }
}

/// The facts of every page.
pub(super) struct Facts {
    pub(super) pages: Vec<PageFacts>,
    /// Where each text with placeholders starts. Includes regions when
    /// resolving page references.
    pub(super) first_pages: HashMap<BoxId, usize>,
    anchor_pages: HashMap<String, usize>,
}

impl Facts {
    pub(super) fn total(&self) -> usize {
        self.pages.len()
    }

    /// The text of `fields` on page `page`.
    fn resolve(
        &self,
        fields: &FieldText,
        page: usize,
        limit: usize,
    ) -> Result<ResolvedText, Error> {
        let Some(facts) = self.pages.get(page) else {
            return Ok(ResolvedText::default());
        };
        fill_text(
            fields,
            limit,
            facts.number,
            facts.format,
            |scope| match scope {
                PageScope::Document => self.total(),
                PageScope::Section => facts.section_pages,
            },
            |name, select| {
                facts
                    .markers
                    .get(name)
                    .map_or("", |values| values.select(select))
            },
            |target| {
                let page = *self.anchor_pages.get(target)?;
                let facts = self.pages.get(page)?;
                Some((facts.number, facts.format))
            },
        )
    }

    /// The text of `fields` on page `page`, or `None` when it is the text
    /// they were shaped with.
    pub(super) fn changed_text(
        &self,
        fields: &FieldText,
        page: usize,
        limit: usize,
    ) -> Result<Option<ResolvedText>, Error> {
        let text = self.resolve(fields, page, limit)?;
        Ok((text != fields.current).then_some(text))
    }

    /// A target may be absent from an intermediate pass when a variant is
    /// inactive. Report unplaced targets of visible references once stable.
    pub(super) fn validate_references(&self, tree: &BoxTree) -> Result<(), Error> {
        for &id in &tree.reference_fields {
            if !self.first_pages.contains_key(&id) {
                continue;
            }
            let Some(fields) = tree.text(id).and_then(|leaf| leaf.fields.as_ref()) else {
                continue;
            };
            for (index, segment) in fields.segments.iter().enumerate() {
                if let Segment::PageReference(target, _, path) = segment
                    && !self.anchor_pages.contains_key(target)
                {
                    return Err(Error::new(
                        ErrorCode::InvalidDocument,
                        format!("the page reference target #{target} has no placed destination"),
                    )
                    .at(match path {
                        Some(path) => format!("{}{path}.target", tree.path(id)),
                        None => format!("{}.text[{index}].target", tree.path(id)),
                    }));
                }
            }
        }
        Ok(())
    }
}

/// Estimated values for shaping text before pagination.
pub(super) fn estimate(tree: &BoxTree, field: &FieldText) -> Result<ResolvedText, Error> {
    let numbering = tree
        .templates
        .get(field.template)
        .map(|template| template.numbering);
    let number = numbering.and_then(|numbering| numbering.start).unwrap_or(1);
    let format = numbering.map_or(PageNumberFormat::Decimal, |numbering| numbering.format);
    fill_text(
        field,
        tree.max_text_bytes,
        u64::from(number),
        format,
        |_| tree.templates.len().max(1),
        |name, _| {
            tree.marker_first_values
                .get(name)
                .and_then(Option::as_deref)
                .unwrap_or("")
        },
        |_| None,
    )
}

fn fill_text<'a>(
    fields: &FieldText,
    limit: usize,
    number: u64,
    format: PageNumberFormat,
    count: impl Fn(PageScope) -> usize,
    marker: impl Fn(usize, MarkerSelect) -> &'a str,
    reference: impl Fn(&str) -> Option<(u64, PageNumberFormat)>,
) -> Result<ResolvedText, Error> {
    let mut text = String::new();
    let mut ends = fields
        .inline
        .then(|| Vec::with_capacity(fields.segments.len()));
    for segment in &fields.segments {
        let mut push_number = |value, style| -> Result<(), Error> {
            if matches!(
                style,
                PageNumberFormat::UpperAlpha | PageNumberFormat::LowerAlpha
            ) {
                crate::text::check_text_bytes(text.len().saturating_add(alpha_len(value)), limit)?;
            }
            push_field(&mut text, &format_number(value, style), limit)
        };
        match segment {
            Segment::PageNumber(own) => push_number(number, own.unwrap_or(format))?,
            Segment::PageReference(target, own, _) => match reference(target) {
                Some((number, format)) => push_number(number, own.unwrap_or(format))?,
                // A provisional value for measuring unresolved references.
                None => push_field(&mut text, "?", limit)?,
            },
            Segment::TotalPages(scope, own) => push_number(count(*scope) as u64, *own)?,
            Segment::Text(literal) => push_field(&mut text, literal, limit)?,
            Segment::Marker(name, select) => push_field(&mut text, marker(*name, *select), limit)?,
        }
        if let Some(ends) = &mut ends {
            ends.push(text.len());
        }
    }
    Ok(ResolvedText { text, ends })
}

fn push_field(text: &mut String, part: &str, limit: usize) -> Result<(), Error> {
    crate::text::check_text_bytes(text.len().saturating_add(part.len()), limit)?;
    text.push_str(part);
    Ok(())
}

/// A page number in `style`. Roman numerals cover 1–3,999 and fall back
/// to decimal beyond, like CSS counters; letters repeat (`aa`, `bb`) as in
/// PDF page labels.
pub(super) fn format_number(value: u64, style: PageNumberFormat) -> String {
    match style {
        PageNumberFormat::Decimal => value.to_string(),
        PageNumberFormat::LowerRoman => {
            roman(value).map_or_else(|| value.to_string(), |roman| roman.to_lowercase())
        }
        PageNumberFormat::UpperRoman => roman(value).unwrap_or_else(|| value.to_string()),
        PageNumberFormat::LowerAlpha => alpha(value, b'a'),
        PageNumberFormat::UpperAlpha => alpha(value, b'A'),
    }
}

fn roman(value: u64) -> Option<String> {
    const NUMERALS: [(u64, &str); 13] = [
        (1000, "M"),
        (900, "CM"),
        (500, "D"),
        (400, "CD"),
        (100, "C"),
        (90, "XC"),
        (50, "L"),
        (40, "XL"),
        (10, "X"),
        (9, "IX"),
        (5, "V"),
        (4, "IV"),
        (1, "I"),
    ];
    if !(1..=3999).contains(&value) {
        return None;
    }
    let mut rest = value;
    let mut out = String::new();
    for (amount, numeral) in NUMERALS {
        while rest >= amount {
            out.push_str(numeral);
            rest -= amount;
        }
    }
    Some(out)
}

fn alpha(value: u64, base: u8) -> String {
    let Some(index) = value.checked_sub(1) else {
        return value.to_string();
    };
    // 26 letters; the letter repeats once more every 26 pages.
    let letter = char::from(base + u8::try_from(index % 26).unwrap_or(0));
    std::iter::repeat_n(letter, alpha_len(value)).collect()
}

fn alpha_len(value: u64) -> usize {
    (value.saturating_sub(1) / 26 + 1).min(1_000) as usize
}

/// A marker set on a page, in document order.
struct Assignment<'t> {
    name: usize,
    value: &'t Arc<str>,
    /// Set before any line or atomic box of the page.
    at_start: bool,
}

/// Collects each page's numbers, counts, markers and referenced destinations.
pub(super) fn collect(tree: &BoxTree, pagination: &Pagination) -> Facts {
    let mut pages = Vec::with_capacity(pagination.pages.len());
    let has_references = !tree.reference_fields.is_empty();
    let (anchor_pages, mut first_pages) = if has_references {
        reference_pages(tree, pagination)
    } else {
        Default::default()
    };
    let mut current: Vec<Option<Arc<str>>> = vec![None; tree.marker_names.len()];
    let mut number: u64 = 0;
    for (index, page) in pagination.pages.iter().enumerate() {
        let template = tree.templates.get(page.template);
        let numbering = template.map(|template| template.numbering);
        let first_of_template = index == 0
            || pagination
                .pages
                .get(index - 1)
                .is_none_or(|previous| previous.template != page.template);
        number = match numbering.and_then(|numbering| numbering.start) {
            Some(start) if first_of_template => u64::from(start),
            _ => number + 1,
        };
        let mut assignments = Vec::new();
        if tree.has_dynamic_content && (!has_references || !tree.marker_names.is_empty()) {
            let mut walker = Walker {
                tree,
                page: index,
                content_seen: false,
                assignments: &mut assignments,
                first_pages: (!has_references).then_some(&mut first_pages),
            };
            for fragment in &page.fragments {
                walker.fragment(fragment.node, &fragment.kind);
            }
        }
        let mut markers: Vec<_> = current
            .iter()
            .map(|entry| MarkerValues {
                entry: entry.clone(),
                ..MarkerValues::default()
            })
            .collect();
        for assignment in assignments {
            let Some(values) = markers.get_mut(assignment.name) else {
                continue;
            };
            if values.first.is_none() {
                values.first = Some(Arc::clone(assignment.value));
                if assignment.at_start {
                    values.start = Some(Arc::clone(assignment.value));
                }
            }
            values.last = Some(Arc::clone(assignment.value));
            current[assignment.name] = Some(Arc::clone(assignment.value));
        }
        pages.push(PageFacts {
            number,
            format: numbering.map_or(PageNumberFormat::Decimal, |numbering| numbering.format),
            template: page.template,
            section_pages: 0,
            markers,
        });
    }
    // Section counts once every page of each template is known.
    let mut start = 0;
    while start < pages.len() {
        let template = pages[start].template;
        let end = pages[start..]
            .iter()
            .position(|facts| facts.template != template)
            .map_or(pages.len(), |offset| start + offset);
        for facts in &mut pages[start..end] {
            facts.section_pages = end - start;
        }
        start = end;
    }
    Facts {
        pages,
        first_pages,
        anchor_pages,
    }
}

/// Walks one page's fragments (and the subtrees of atomic ones) for
/// markers and the first page of each text with placeholders.
struct Walker<'t, 'a> {
    tree: &'t BoxTree,
    page: usize,
    content_seen: bool,
    assignments: &'a mut Vec<Assignment<'t>>,
    first_pages: Option<&'a mut HashMap<BoxId, usize>>,
}

impl<'t> Walker<'t, '_> {
    fn fragment(&mut self, id: BoxId, kind: &FragmentKind) {
        match kind {
            FragmentKind::Box { first, .. } => {
                if *first {
                    self.node(id);
                }
            }
            FragmentKind::Lines { lines, .. } => {
                if lines.start == 0 {
                    self.node(id);
                }
                self.content_seen = true;
            }
            FragmentKind::Atomic { .. } | FragmentKind::Positioned => {
                self.subtree(id);
                self.content_seen = true;
            }
            FragmentKind::Totals { .. } => self.content_seen = true,
            FragmentKind::TableLines(_) => {}
        }
    }

    /// Markers and placeholders of one box where it starts.
    fn node(&mut self, id: BoxId) {
        let node = self.tree.node(id);
        if !node.dynamic {
            return;
        }
        for (name, value) in node.markers().into_iter().flatten() {
            self.assignments.push(Assignment {
                name: *name,
                value,
                at_start: !self.content_seen,
            });
        }
        if let Some(first_pages) = self.first_pages.as_deref_mut()
            && let BoxKind::Text(leaf_index) = node.kind
            && self.tree.text_at(leaf_index).fields.is_some()
        {
            first_pages.entry(id).or_insert(self.page);
        }
    }

    /// A box painted whole: its own markers, then its descendants' in
    /// document order. Children follow painting: an absolutely positioned
    /// descendant counts with its containing block, which may be placed
    /// on another page, not with this box.
    fn subtree(&mut self, id: BoxId) {
        let tree = self.tree;
        let node = tree.node(id);
        if !node.dynamic || node.is_hidden() {
            return;
        }
        self.node(id);
        painted_children(tree, id, 0.0, 0.0, |child, _, _| self.subtree(child));
    }
}

impl BoxTree {
    /// Texts with placeholders in the content whose values on the page they
    /// start on differ from those they were laid out with.
    pub(super) fn pending_body_fields(
        &self,
        facts: &Facts,
    ) -> Result<Vec<(BoxId, ResolvedText)>, Error> {
        let mut pending = Vec::new();
        for &id in &self.body_fields {
            let Some(&page) = facts.first_pages.get(&id) else {
                continue;
            };
            if let Some(leaf) = self.text(id)
                && let Some(fields) = &leaf.fields
                && let Some(text) = facts
                    .changed_text(fields, page, self.max_text_bytes)
                    .map_err(|error| error.at(self.path(id)))?
            {
                pending.push((id, text));
            }
        }
        Ok(pending)
    }

    /// Shapes the pending texts for the next layout pass.
    pub(super) fn apply_body_fields(
        &mut self,
        pending: Vec<(BoxId, ResolvedText)>,
        typesetter: &mut crate::text::Typesetter<'_>,
    ) -> Result<(), crate::error::Error> {
        for (id, text) in pending {
            if let Some(leaf) = self.text_mut(id)
                && let Err(error) = leaf.set_resolved(typesetter, text)
            {
                return Err(error.at(self.path(id)));
            }
        }
        Ok(())
    }
}
