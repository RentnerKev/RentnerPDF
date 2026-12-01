//! Coverage against Tailwind's own class and variant lists
//! (`fixtures/classname/tailwind-*.txt`, `bun run fixtures:tailwind`):
//! every class Tailwind CSS IntelliSense suggests is supported, unsupported
//! with advice or without effect on paper, never unknown.

use crate::style::StyleSystem;
use crate::style::variant::{VariantKind, classify};
use crate::warning::WarningCode;

pub(super) const CLASSES: &str =
    include_str!("../../../../../../fixtures/classname/tailwind-classes.txt");
pub(super) const VARIANTS: &str =
    include_str!("../../../../../../fixtures/classname/tailwind-variants.txt");

/// The entries of a list file, without its header.
pub(super) fn entries(list: &str) -> impl Iterator<Item = &str> {
    list.lines()
        .filter(|line| !line.starts_with('#') && !line.trim().is_empty())
}

/// How RentnerPDF treats one class.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Support {
    Supported,
    Unsupported,
    NoEffect,
    Unknown,
}

pub(super) fn support(system: &StyleSystem, class: &str) -> Support {
    match system
        .class_list(class)
        .issues()
        .first()
        .map(|issue| issue.code)
    {
        None => Support::Supported,
        Some(WarningCode::UnsupportedClass | WarningCode::IgnoredVariant) => Support::Unsupported,
        Some(WarningCode::NoEffect) => Support::NoEffect,
        Some(_) => Support::Unknown,
    }
}

/// `bg-red-500` → `bg`, `-mt-2` → `mt`, `break-inside-avoid` → `break`.
pub(super) fn family(class: &str) -> &str {
    let class = class.trim_start_matches('-');
    class.split('-').next().unwrap_or(class)
}

#[test]
fn every_tailwind_class_is_classified() {
    let system = StyleSystem::new();
    let unknown: Vec<&str> = entries(CLASSES)
        .filter(|class| support(&system, class) == Support::Unknown)
        .collect();
    assert!(
        unknown.is_empty(),
        "{} unknown classes: {unknown:?}",
        unknown.len()
    );
}

#[test]
fn every_tailwind_variant_is_classified() {
    let unknown: Vec<&str> = entries(VARIANTS)
        .filter(|variant| classify(variant) == VariantKind::Unknown)
        .collect();
    assert!(unknown.is_empty(), "unknown variants: {unknown:?}");
}

#[test]
fn flex_fractions_set_a_percentage_basis() {
    use crate::style::decl::Size;
    use crate::style::units::Length;
    let style = super::style(&StyleSystem::new(), "flex-1/4");
    assert_eq!(style.flex_grow, Some(1.0));
    assert_eq!(style.flex_shrink, Some(1.0));
    assert_eq!(style.flex_basis, Some(Size::Length(Length::percent(25.0))));
}
