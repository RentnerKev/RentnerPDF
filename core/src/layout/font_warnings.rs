//! Warnings about the fonts of a laid out document: families that are not
//! registered and characters that no font covers.

use std::collections::HashSet;
use std::sync::Arc;

use super::text::{PreparedParagraph, TextLeaf};
use super::tree::{BoxId, BoxTree, MarkShape};
use crate::assets::Assets;
use crate::hash::FxHashSet;
use crate::text::FontRegistry;
use crate::warning::{Warning, WarningCode};

pub(super) fn font_warnings(tree: &BoxTree, fonts: &FontRegistry, assets: &Assets) -> Vec<Warning> {
    // Most documents need neither, which their texts tell without a walk
    // through all boxes.
    let names_families = tree
        .texts
        .iter()
        .any(|leaf| leaf.inline.is_some() || !leaf.paragraph.style.font_family.is_empty())
        || marker_texts(tree).any(|(_, leaf)| !leaf.paragraph.style.font_family.is_empty())
        || assets
            .svgs()
            .any(|(_, svg)| !svg.unregistered_families.is_empty());
    let mut warnings = if names_families {
        unregistered_families(tree, fonts, assets)
    } else {
        Vec::new()
    };
    let mut texts = tree
        .texts
        .iter()
        .chain(marker_texts(tree).map(|(_, leaf)| leaf));
    if texts.any(|leaf| !leaf.missing().is_empty()) {
        warnings.append(&mut missing_glyphs(tree));
    }
    warnings
}

/// The texts of list markers with their items.
fn marker_texts(tree: &BoxTree) -> impl Iterator<Item = (BoxId, &TextLeaf)> {
    tree.list_marks.iter().filter_map(|mark| match &mark.shape {
        MarkShape::Text(leaf) => Some((mark.item, &**leaf)),
        MarkShape::Symbol { .. } => None,
    })
}

/// An `UNREGISTERED_FONT` warning for every family that text or an SVG asks
/// for and no font has, in document order; each family is reported once, at
/// the first node that asks for it.
fn unregistered_families(tree: &BoxTree, fonts: &FontRegistry, assets: &Assets) -> Vec<Warning> {
    // Text nodes of the same style share their paragraph.
    let mut paragraphs: FxHashSet<*const PreparedParagraph> = FxHashSet::default();
    let mut svgs: FxHashSet<u32> = FxHashSet::default();
    let mut reported: HashSet<String> = HashSet::new();
    let mut warnings = Vec::new();
    let mut report = |id: BoxId, family: &str| {
        if reported.insert(family.to_ascii_lowercase()) {
            warnings.push(fonts.unregistered_warning(family).at(tree.path(id)));
        }
    };
    for (index, node) in tree.nodes.iter().enumerate() {
        let id = BoxId::from_index(index);
        if let Some(asset) = node.image_asset() {
            if let Some(svg) = assets.svg(asset)
                && svgs.insert(asset)
            {
                for family in &svg.unregistered_families {
                    report(id, family);
                }
            }
            continue;
        }
        let Some(leaf_index) = node.text_index() else {
            continue;
        };
        let leaf = tree.text_at(leaf_index);
        let spans = leaf
            .inline
            .iter()
            .flat_map(|inline| inline.styles.iter().map(|style| &style.paragraph));
        for paragraph in std::iter::once(&leaf.paragraph).chain(spans) {
            let families = &paragraph.style.font_family;
            if families.is_empty() || !paragraphs.insert(Arc::as_ptr(paragraph)) {
                continue;
            }
            if let Some(family) = fonts.unregistered_family(families) {
                report(id, family);
            }
        }
    }
    for (id, leaf) in marker_texts(tree) {
        let families = &leaf.paragraph.style.font_family;
        if !families.is_empty()
            && paragraphs.insert(Arc::as_ptr(&leaf.paragraph))
            && let Some(family) = fonts.unregistered_family(families)
        {
            report(id, family);
        }
    }
    warnings
}

/// Characters listed in one `MISSING_GLYPH` warning at most.
const MAX_LISTED_CHARACTERS: usize = 16;

/// A `MISSING_GLYPH` warning for every text node with characters no font
/// covers, in document order; each character is reported once, at the
/// first node that has it.
fn missing_glyphs(tree: &BoxTree) -> Vec<Warning> {
    let mut reported: HashSet<char> = HashSet::new();
    let mut warnings = Vec::new();
    let texts = tree.nodes.iter().enumerate().filter_map(|(index, node)| {
        let leaf = tree.text_at(node.text_index()?);
        Some((BoxId::from_index(index), leaf))
    });
    for (id, leaf) in texts.chain(marker_texts(tree)) {
        let new: Vec<char> = leaf
            .missing()
            .iter()
            .copied()
            .filter(|&c| reported.insert(c))
            .collect();
        if new.is_empty() {
            continue;
        }
        let mut listed: Vec<String> = new
            .iter()
            .take(MAX_LISTED_CHARACTERS)
            .map(|c| format!("U+{:04X} “{c}”", u32::from(*c)))
            .collect();
        if new.len() > MAX_LISTED_CHARACTERS {
            listed.push(format!("{} more", new.len() - MAX_LISTED_CHARACTERS));
        }
        let message = format!(
            "no registered font covers {}; register a font that does (they draw as empty boxes)",
            listed.join(", ")
        );
        warnings.push(Warning::new(WarningCode::MissingGlyph, message).at(tree.path(id)));
    }
    warnings
}
