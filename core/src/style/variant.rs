//! Variants with a meaning on paper. Interactive and screen variants never match.

use super::decl::Direction;
use super::document::ComputedId;

/// Bit set of node conditions a class depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(crate) struct Conditions(u16);

impl Conditions {
    pub(crate) const NONE: Self = Self(0);
    pub(crate) const FIRST: Self = Self(1);
    pub(crate) const LAST: Self = Self(1 << 1);
    pub(crate) const ONLY: Self = Self(1 << 2);
    pub(crate) const ODD: Self = Self(1 << 3);
    pub(crate) const EVEN: Self = Self(1 << 4);
    pub(crate) const LTR: Self = Self(1 << 5);
    pub(crate) const RTL: Self = Self(1 << 6);
    /// `print:` always matches but still sorts after base utilities, like in CSS.
    pub(crate) const PRINT: Self = Self(1 << 7);
    /// `marker:` holds for no node: its rules are those of the markers of
    /// list items, which have a cascade of their own.
    pub(crate) const MARKER: Self = Self(1 << 8);

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub(crate) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Tailwind sorts variant rules by a bit mask of variant registration
    /// order; these bits follow that order (first, last, only, odd, even,
    /// ltr, rtl, print), so the numeric value is the cascade order.
    pub(crate) const fn sort_key(self) -> u16 {
        self.0
    }
}

/// Position of a node among its siblings plus its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub(crate) struct NodeContext {
    /// Zero-based index and sibling count; `None` for nodes without siblings context.
    pub(crate) sibling: Option<(usize, usize)>,
    pub(crate) direction: Direction,
    /// The parent's style if its `space-*` or `divide-*` apply to the node.
    pub(crate) between: Option<ComputedId>,
}

impl NodeContext {
    pub(crate) fn new(index: usize, count: usize, direction: Direction) -> Self {
        Self {
            sibling: Some((index, count)),
            direction,
            between: None,
        }
    }

    /// The same position below a parent whose style `between` puts space or
    /// lines between its children: they apply to every child but the last.
    pub(crate) fn with_between(self, between: Option<ComputedId>, is_last: bool) -> Self {
        Self {
            between: between.filter(|_| !is_last),
            ..self
        }
    }

    /// The same position with the node's own direction.
    pub(crate) fn with_direction(self, direction: Direction) -> Self {
        Self { direction, ..self }
    }

    /// Conditions that hold for this node.
    pub(crate) fn conditions(&self) -> Conditions {
        let mut bits = Conditions::PRINT;
        if let Some((index, count)) = self.sibling {
            if index == 0 {
                bits = bits.union(Conditions::FIRST);
            }
            if index + 1 == count {
                bits = bits.union(Conditions::LAST);
            }
            if count == 1 {
                bits = bits.union(Conditions::ONLY);
            }
            // CSS `:nth-child(odd)` counts from 1.
            bits = bits.union(if index % 2 == 0 {
                Conditions::ODD
            } else {
                Conditions::EVEN
            });
        }
        bits.union(match self.direction {
            Direction::Ltr => Conditions::LTR,
            Direction::Rtl => Conditions::RTL,
        })
    }
}

/// Classification of one variant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VariantKind {
    Active(Conditions),
    /// Never matches on paper; the class is dropped with `IGNORED_VARIANT`.
    Ignored(&'static str),
    /// A Tailwind variant with a meaning on paper that RentnerPDF does not
    /// implement yet (`nth-3:`, `not-first:`, arbitrary `[&>p]:`).
    Unsupported,
    Unknown,
}

pub(crate) const INTERACTIVE: &[&str] = &[
    "hover",
    "focus",
    "focus-within",
    "focus-visible",
    "active",
    "visited",
    "target",
    "disabled",
    "enabled",
    "checked",
    "indeterminate",
    "default",
    "required",
    "optional",
    "valid",
    "invalid",
    "user-valid",
    "user-invalid",
    "in-range",
    "out-of-range",
    "placeholder-shown",
    "autofill",
    "read-only",
    "open",
    "inert",
    "starting",
    "details-content",
    "placeholder",
    "file",
    "selection",
    "backdrop",
    "before",
    "after",
    "first-line",
    "first-letter",
];

pub(crate) const SCREEN: &[&str] = &[
    "dark",
    "motion-safe",
    "motion-reduce",
    "contrast-more",
    "contrast-less",
    "forced-colors",
    "inverted-colors",
    "noscript",
    "portrait",
    "landscape",
    "pointer-fine",
    "pointer-coarse",
    "pointer-none",
    "any-pointer-fine",
    "any-pointer-coarse",
    "any-pointer-none",
    "sm",
    "md",
    "lg",
    "xl",
    "2xl",
];

pub(crate) const STATE_PREFIXES: &[&str] = &[
    "group-",
    "peer-",
    "has-",
    "aria-",
    "data-",
    "supports-",
    "not-supports-",
    "in-",
];

pub(crate) const SCREEN_PREFIXES: &[&str] = &["max-", "min-", "@"];

/// Tailwind structural variants without an implementation yet.
pub(crate) const UNSUPPORTED: &[&str] = &[
    "first-of-type",
    "last-of-type",
    "only-of-type",
    "empty",
    "*",
    "**",
];

pub(crate) const UNSUPPORTED_PREFIXES: &[&str] = &["nth-", "not-", "["];

pub(crate) fn classify(variant: &str) -> VariantKind {
    let active = match variant {
        "first" => Some(Conditions::FIRST),
        "last" => Some(Conditions::LAST),
        "only" => Some(Conditions::ONLY),
        "odd" => Some(Conditions::ODD),
        "even" => Some(Conditions::EVEN),
        "ltr" => Some(Conditions::LTR),
        "rtl" => Some(Conditions::RTL),
        "print" => Some(Conditions::PRINT),
        "marker" => Some(Conditions::MARKER),
        _ => None,
    };
    if let Some(conditions) = active {
        return VariantKind::Active(conditions);
    }
    if INTERACTIVE.contains(&variant) {
        return VariantKind::Ignored("interactive state never occurs on paper");
    }
    if SCREEN.contains(&variant)
        || SCREEN_PREFIXES
            .iter()
            .any(|prefix| variant.starts_with(prefix))
    {
        return VariantKind::Ignored("screen and media variants never match on paper");
    }
    if STATE_PREFIXES
        .iter()
        .any(|prefix| variant.starts_with(prefix))
    {
        return VariantKind::Ignored("state variants never match on paper");
    }
    if UNSUPPORTED.contains(&variant)
        || UNSUPPORTED_PREFIXES
            .iter()
            .any(|prefix| variant.starts_with(prefix))
    {
        return VariantKind::Unsupported;
    }
    VariantKind::Unknown
}
