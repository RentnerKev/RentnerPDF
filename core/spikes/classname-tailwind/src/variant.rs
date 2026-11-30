//! Variants with a meaning on paper. Interactive and screen variants never match.

use crate::style::Direction;

/// Bit set of node conditions a class depends on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Conditions(u8);

impl Conditions {
    pub const NONE: Self = Self(0);
    pub const FIRST: Self = Self(1);
    pub const LAST: Self = Self(1 << 1);
    pub const ONLY: Self = Self(1 << 2);
    pub const ODD: Self = Self(1 << 3);
    pub const EVEN: Self = Self(1 << 4);
    pub const LTR: Self = Self(1 << 5);
    pub const RTL: Self = Self(1 << 6);
    /// `print:` always matches but still sorts after base utilities, like in CSS.
    pub const PRINT: Self = Self(1 << 7);

    #[must_use]
    pub const fn bits(self) -> u8 {
        self.0
    }

    #[must_use]
    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    #[must_use]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Conditions without `print:` (which always holds).
    #[must_use]
    pub const fn required(self) -> Self {
        Self(self.0 & !Self::PRINT.0)
    }

    /// Tailwind sorts variant rules by a bit mask of variant registration
    /// order; these bits follow that order (first, last, only, odd, even,
    /// ltr, rtl, print), so the numeric value is the cascade order.
    #[must_use]
    pub const fn sort_key(self) -> u8 {
        self.0
    }
}

/// Position of a node among its siblings plus its direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct NodeContext {
    /// Zero-based index and sibling count; `None` for nodes without siblings context.
    pub sibling: Option<(usize, usize)>,
    pub direction: Direction,
}

impl NodeContext {
    #[must_use]
    pub fn new(index: usize, count: usize, direction: Direction) -> Self {
        Self {
            sibling: Some((index, count)),
            direction,
        }
    }

    /// Conditions that hold for this node.
    #[must_use]
    pub fn conditions(&self) -> Conditions {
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
    /// Never matches on paper; the class is dropped with a warning.
    Ignored(&'static str),
    Unsupported,
}

const INTERACTIVE: &[&str] = &[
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
    "marker",
    "selection",
    "backdrop",
    "before",
    "after",
    "first-line",
    "first-letter",
];

const SCREEN: &[&str] = &[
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

const STATE_PREFIXES: &[&str] = &[
    "group-",
    "peer-",
    "has-",
    "aria-",
    "data-",
    "supports-",
    "not-supports-",
    "in-",
];

const SCREEN_PREFIXES: &[&str] = &["max-", "min-", "@"];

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
    VariantKind::Unsupported
}
