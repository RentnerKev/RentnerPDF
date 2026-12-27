//! "Did you mean" suggestions for unknown classes and other names (only
//! computed on failure).

use super::theme::Theme;
use super::utilities::{Emit, FUNCTIONAL, Registry, STATIC};

/// Longer names get no suggestion, because comparing them takes time and
/// memory for every pair of their letters.
const MAX_COMPARED: usize = 64;

#[derive(Default)]
struct Distance {
    left: Vec<char>,
    right: Vec<char>,
    table: Vec<usize>,
}

impl Distance {
    fn set_left(&mut self, text: &str) {
        self.left.clear();
        self.left.extend(text.chars());
    }

    /// Optimal-string-alignment distance (Levenshtein plus adjacent
    /// transpositions, so `felx` is one edit from `flex`), up to `limit`.
    fn compare(&mut self, right: &str, limit: usize) -> Option<usize> {
        self.right.clear();
        self.right.extend(right.chars());
        let Self { left, right, table } = self;
        if left.len() > MAX_COMPARED || left.len().abs_diff(right.len()) > limit {
            return None;
        }
        let width = right.len() + 1;
        table.resize((left.len() + 1) * width, 0);
        let at = |table: &[usize], row: usize, column: usize| {
            table
                .get(row * width + column)
                .copied()
                .unwrap_or(usize::MAX - 1)
        };
        for row in 0..=left.len() {
            for column in 0..=right.len() {
                let value = if row == 0 || column == 0 {
                    row + column
                } else {
                    let left_char = left.get(row - 1);
                    let right_char = right.get(column - 1);
                    let cost = usize::from(left_char != right_char);
                    let mut value = (at(table, row - 1, column) + 1)
                        .min(at(table, row, column - 1) + 1)
                        .min(at(table, row - 1, column - 1) + cost);
                    if row > 1
                        && column > 1
                        && left_char == right.get(column - 2)
                        && left.get(row - 2) == right_char
                    {
                        value = value.min(at(table, row - 2, column - 2) + 1);
                    }
                    value
                };
                if let Some(slot) = table.get_mut(row * width + column) {
                    *slot = value;
                }
            }
        }
        let result = at(table, left.len(), right.len());
        (result <= limit).then_some(result)
    }
}

/// The candidate closest to `name`, regardless of case.
pub(crate) fn closest<'a>(
    name: &str,
    candidates: impl IntoIterator<Item = &'a str>,
) -> Option<&'a str> {
    let mut distance = Distance::default();
    distance.set_left(&name.to_ascii_lowercase());
    let limit = (distance.left.len() / 4).clamp(1, 3);
    candidates
        .into_iter()
        .filter_map(|candidate| {
            let score = distance.compare(&candidate.to_ascii_lowercase(), limit)?;
            Some((score, candidate))
        })
        .min_by_key(|(score, _)| *score)
        .map(|(_, candidate)| candidate)
}

/// CSS property names people type instead of Tailwind roots.
const ROOT_ALIASES: &[(&str, &str)] = &[
    ("padding", "p"),
    ("margin", "m"),
    ("width", "w"),
    ("height", "h"),
    ("background", "bg"),
    ("color", "text"),
    ("font-size", "text"),
    ("font-weight", "font"),
    ("line-height", "leading"),
    ("letter-spacing", "tracking"),
    ("radius", "rounded"),
    ("border-radius", "rounded"),
    ("opacity", "opacity"),
];

/// Theme keys that are valid values for a root's emit kind.
fn value_keys(emit: Emit, theme: &Theme) -> Vec<&str> {
    match emit {
        Emit::Background
        | Emit::GradientStop(_)
        | Emit::Decoration
        | Emit::Border(_)
        | Emit::Outline
        | Emit::Ring(_)
        | Emit::RingOffset => theme.color_keys().collect(),
        Emit::Shadow(side) => theme.shadow_keys(side).chain(theme.color_keys()).collect(),
        Emit::Text => theme.text_keys().chain(theme.color_keys()).collect(),
        Emit::Font => theme.font_keys().collect(),
        Emit::Rounded(_) => theme.radius_keys().collect(),
        _ => Vec::new(),
    }
}

/// Best suggestion for an unknown utility name (without variants and `!`).
pub(crate) fn suggest(name: &str, registry: &Registry, theme: &Theme) -> Option<String> {
    let mut distance = Distance::default();
    distance.set_left(name);
    let limit = (distance.left.len() / 4).clamp(1, 3);
    let mut best: Option<(usize, String)> = None;
    let mut consider = |candidate: String, score: usize| {
        if candidate != name && best.as_ref().is_none_or(|(current, _)| score < *current) {
            best = Some((score, candidate));
        }
    };
    for entry in STATIC {
        if let Some(score) = distance.compare(entry.name, limit) {
            consider(entry.name.to_owned(), score);
        }
    }
    for (index, _) in name.match_indices('-') {
        let (Some(prefix), Some(rest)) = (name.get(..index), name.get(index + 1..)) else {
            continue;
        };
        // Known root, misspelled value: compare against theme keys.
        if let Some(functional) = registry.functional(prefix) {
            distance.set_left(rest);
            for key in value_keys(functional.emit, theme) {
                if let Some(score) = distance.compare(key, limit) {
                    consider(format!("{prefix}-{key}"), score);
                }
            }
        }
        // Misspelled root (or a CSS property name), keep the value.
        let roots = FUNCTIONAL
            .iter()
            .map(|functional| (functional.root, functional.root))
            .chain(ROOT_ALIASES.iter().copied());
        distance.set_left(prefix);
        for (spelling, root) in roots {
            if let Some(score) = distance.compare(spelling, limit.min(2)) {
                let candidate = format!("{root}-{rest}");
                if registry.resolve(&candidate, false, theme).is_ok()
                    || registry.is_static(&candidate)
                {
                    consider(candidate, score);
                }
            }
        }
    }
    best.map(|(_, candidate)| candidate)
}

#[cfg(test)]
mod tests {
    use super::closest;

    #[test]
    fn long_names_are_not_compared() {
        for (length, expected) in [(64, true), (65, false), (16_000, false)] {
            let candidate = "x".repeat(length + 1);
            let found = closest(&"x".repeat(length), [candidate.as_str()]);
            assert_eq!(found.is_some(), expected, "{length}");
        }
    }
}
