//! Parsing a whole `className` string and the cascade that turns it, plus a
//! node's typed `style`, into a [`ComputedStyle`].
//!
//! The cascade (D-08): per property the last class wins; variant rules come
//! after base rules in Tailwind's variant order; typed `style` properties come
//! after all normal class rules and `!important` class rules after those, like
//! inline styles in CSS; font-size pairs behave as in Tailwind v4 (see
//! [`Cascade`]).

use std::borrow::Cow;
use std::ops::Range;
use std::sync::{Arc, OnceLock};

use super::between::BetweenStyle;
use super::candidate::{Base, CandidateError, parse_candidate};
use super::computed::{Cascade, ComputedStyle, Origin};
use super::decl::{Corner, Decl, Side, parse_font_variation_settings};
use super::list::MarkerStyle;
use super::suggest::suggest;
use super::theme::Theme;
use super::utilities::{Registry, UtilityError, unsupported};
use super::values::truncated;
use super::variant::{Conditions, NodeContext, VariantKind, classify};
use crate::warning::WarningCode;

/// Bytes of one class token; longer tokens are dropped with a warning.
const MAX_CLASS_BYTES: usize = 512;
/// Variants on one class (`odd:print:…`).
const MAX_VARIANTS: usize = 8;

/// Arbitrary properties allowed in `[property:value]` form; each maps to the
/// equivalent utility, so the same tables validate the value.
/// `font-variation-settings`, which has no utility, is parsed on its own.
const SAFE_ARBITRARY_PROPERTIES: &[&str] = &[
    "orphans",
    "widows",
    "break-before",
    "break-after",
    "break-inside",
    "hyphens",
    "font-stretch",
];

/// A problem with one class token; the class is ignored.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ClassIssue {
    pub(crate) code: WarningCode,
    pub(crate) class: Box<str>,
    pub(crate) message: String,
    pub(crate) suggestion: Option<String>,
}

/// One class token after parsing.
#[derive(Debug, Clone, PartialEq)]
struct ParsedClass {
    conditions: Conditions,
    important: bool,
    decls: Cow<'static, [Decl]>,
    issue: Option<ClassIssue>,
}

impl ParsedClass {
    fn dropped(
        class: &str,
        code: WarningCode,
        message: impl Into<String>,
        suggestion: Option<String>,
    ) -> Self {
        Self {
            conditions: Conditions::NONE,
            important: false,
            decls: Cow::Borrowed(&[]),
            issue: Some(ClassIssue {
                class: class.into(),
                code,
                message: message.into(),
                suggestion,
            }),
        }
    }
}

fn parse_class(token: &str, registry: &Registry, theme: &Theme) -> ParsedClass {
    if token.len() > MAX_CLASS_BYTES {
        return ParsedClass::dropped(
            &truncated(token),
            WarningCode::InvalidValue,
            format!("class is longer than {MAX_CLASS_BYTES} bytes"),
            None,
        );
    }
    let candidate = match parse_candidate(token, MAX_VARIANTS) {
        Ok(candidate) => candidate,
        Err(CandidateError::TooManyVariants) => {
            return ParsedClass::dropped(
                token,
                WarningCode::UnknownClass,
                format!("class has more than {MAX_VARIANTS} variants"),
                None,
            );
        }
        Err(CandidateError::Empty | CandidateError::Unbalanced) => {
            return ParsedClass::dropped(token, WarningCode::UnknownClass, "malformed class", None);
        }
    };
    let mut conditions = Conditions::NONE;
    for variant in &candidate.variants {
        match classify(variant) {
            VariantKind::Active(variant_conditions) => {
                conditions = conditions.union(variant_conditions);
            }
            VariantKind::Ignored(reason) => {
                return ParsedClass::dropped(
                    token,
                    WarningCode::IgnoredVariant,
                    format!("`{variant}:` {reason}; the class is ignored"),
                    None,
                );
            }
            VariantKind::Unsupported => {
                return ParsedClass::dropped(
                    token,
                    WarningCode::UnsupportedClass,
                    format!("variant `{variant}:` is not supported yet"),
                    None,
                );
            }
            VariantKind::Unknown => {
                return ParsedClass::dropped(
                    token,
                    WarningCode::UnknownClass,
                    format!("unknown variant `{variant}:`"),
                    None,
                );
            }
        }
    }
    let resolved = match &candidate.base {
        Base::Utility(name) => registry
            .resolve(name, candidate.negative, theme)
            .map_err(|error| failure(token, name, error, registry, theme)),
        Base::ArbitraryProperty { property, value } if *property == "font-variation-settings" => {
            parse_font_variation_settings(value)
                .map(|settings| Cow::Owned(vec![Decl::FontVariationSettings(settings)]))
                .ok_or_else(|| {
                    ParsedClass::dropped(
                        token,
                        WarningCode::InvalidValue,
                        format!(
                            "`{value}` is not a font-variation-settings value such as `'wght' 650`"
                        ),
                        None,
                    )
                })
        }
        Base::ArbitraryProperty { property, value } => {
            if SAFE_ARBITRARY_PROPERTIES.contains(property) {
                let utility = format!("{property}-{}", value.trim());
                registry.resolve(&utility, false, theme).map_err(|_| {
                    ParsedClass::dropped(
                        token,
                        WarningCode::InvalidValue,
                        format!("`{value}` is not a valid {property} value"),
                        None,
                    )
                })
            } else {
                Err(ParsedClass::dropped(
                    token,
                    WarningCode::UnsupportedClass,
                    format!("arbitrary property `{property}` is not in the supported subset"),
                    None,
                ))
            }
        }
    };
    match resolved {
        Ok(decls)
            if conditions.contains(Conditions::MARKER) && !decls.iter().any(MarkerStyle::takes) =>
        {
            ParsedClass::dropped(
                token,
                WarningCode::NoEffect,
                "has no effect: a list marker takes only a color, fonts and a line height",
                None,
            )
        }
        Ok(decls) => ParsedClass {
            conditions,
            important: candidate.important,
            decls,
            issue: None,
        },
        Err(dropped) => dropped,
    }
}

fn failure(
    token: &str,
    name: &str,
    error: UtilityError,
    registry: &Registry,
    theme: &Theme,
) -> ParsedClass {
    if let Some(entry) = unsupported(name) {
        let code = if entry.no_effect {
            WarningCode::NoEffect
        } else {
            WarningCode::UnsupportedClass
        };
        return ParsedClass::dropped(token, code, entry.advice, None);
    }
    match error {
        UtilityError::NotFound => ParsedClass::dropped(
            token,
            WarningCode::UnknownClass,
            "unknown class",
            suggest(name, registry, theme),
        ),
        UtilityError::InvalidValue(message) => ParsedClass::dropped(
            token,
            WarningCode::InvalidValue,
            message,
            suggest(name, registry, theme),
        ),
        UtilityError::Unsupported(message) => {
            ParsedClass::dropped(token, WarningCode::UnsupportedClass, message, None)
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Rule {
    conditions: Conditions,
    decls: Range<usize>,
}

/// Sibling conditions in memo-index order.
const SIBLING_BITS: [Conditions; 5] = [
    Conditions::FIRST,
    Conditions::LAST,
    Conditions::ONLY,
    Conditions::ODD,
    Conditions::EVEN,
];

/// A parsed `className` string, shared between nodes and renders. The class
/// rules' computed style is memoized per relevant node context.
#[derive(Debug)]
pub(crate) struct ClassList {
    declarations: Box<[Decl]>,
    normal: Vec<Rule>,
    important: Vec<Rule>,
    issues: Vec<ClassIssue>,
    /// Sibling conditions any rule depends on.
    relevant: Conditions,
    uses_direction: bool,
    memo: Box<[OnceLock<Arc<ComputedStyle>>]>,
}

pub(crate) fn parse_class_list(class_name: &str, registry: &Registry, theme: &Theme) -> ClassList {
    let parsed = class_name
        .split_whitespace()
        .map(|token| parse_class(token, registry, theme));
    ClassList::assemble(parsed)
}

impl ClassList {
    fn assemble(classes: impl Iterator<Item = ParsedClass>) -> Self {
        let mut declarations = Vec::new();
        let mut normal = Vec::new();
        let mut important = Vec::new();
        let mut issues = Vec::new();
        for class in classes {
            if let Some(issue) = class.issue {
                issues.push(issue);
            }
            if class.decls.is_empty() {
                continue;
            }
            let start = declarations.len();
            match class.decls {
                Cow::Borrowed(decls) => declarations.extend_from_slice(decls),
                Cow::Owned(decls) => declarations.extend(decls),
            }
            let rule = Rule {
                conditions: class.conditions,
                decls: start..declarations.len(),
            };
            if class.important {
                important.push(rule);
            } else {
                normal.push(rule);
            }
        }
        // Base rules first, then variant rules in Tailwind's variant order;
        // the sort is stable, so the last class wins within one variant set.
        normal.sort_by_key(|rule| rule.conditions.sort_key());
        important.sort_by_key(|rule| rule.conditions.sort_key());
        let all_rules = || normal.iter().chain(&important);
        let relevant = all_rules().fold(Conditions::NONE, |mask, rule| mask.union(rule.conditions));
        let uses_direction = relevant.contains(Conditions::LTR)
            || relevant.contains(Conditions::RTL)
            || declarations.iter().any(is_logical);
        let sibling_bits = SIBLING_BITS
            .iter()
            .filter(|bit| relevant.contains(**bit))
            .count();
        let memo_len = 1usize << (sibling_bits + usize::from(uses_direction));
        Self {
            declarations: declarations.into_boxed_slice(),
            normal,
            important,
            issues,
            relevant,
            uses_direction,
            memo: (0..memo_len).map(|_| OnceLock::new()).collect(),
        }
    }

    /// Problems with individual classes; those classes are ignored.
    pub(crate) fn issues(&self) -> &[ClassIssue] {
        &self.issues
    }

    /// Every declaration of the classes without problems.
    #[cfg(test)]
    pub(crate) fn decls(&self) -> impl Iterator<Item = &Decl> {
        self.normal.iter().chain(&self.important).flat_map(|rule| {
            self.declarations
                .get(rule.decls.clone())
                .unwrap_or_default()
        })
    }

    /// `true` when the result depends on sibling position or direction.
    #[cfg(test)]
    pub(crate) fn is_contextual(&self) -> bool {
        self.memo.len() > 1
    }

    fn memo_index(&self, active: Conditions) -> usize {
        let mut index = 0usize;
        let mut bit = 0usize;
        for condition in SIBLING_BITS {
            if self.relevant.contains(condition) {
                if active.contains(condition) {
                    index |= 1 << bit;
                }
                bit += 1;
            }
        }
        if self.uses_direction && active.contains(Conditions::RTL) {
            index |= 1 << bit;
        }
        index
    }

    pub(crate) fn memo_len(&self) -> usize {
        self.memo.len()
    }

    pub(crate) fn context_index(&self, context: &NodeContext) -> usize {
        if self.memo.len() == 1 {
            0
        } else {
            self.memo_index(context.conditions())
        }
    }

    /// Computed style of the class rules for `context`, shared between nodes
    /// with the same relevant context.
    #[cfg(test)]
    pub(crate) fn resolve(&self, context: &NodeContext) -> Arc<ComputedStyle> {
        self.resolve_at(context, self.context_index(context))
    }

    pub(crate) fn resolve_at(&self, context: &NodeContext, index: usize) -> Arc<ComputedStyle> {
        match self.memo.get(index) {
            Some(slot) => Arc::clone(slot.get_or_init(|| Arc::new(self.compute(context, &[])))),
            None => Arc::new(self.compute(context, &[])),
        }
    }

    /// Computes without memoization: normal class rules, then typed `style`
    /// declarations, then `!important` class rules.
    pub(crate) fn compute(&self, context: &NodeContext, inline: &[Decl]) -> ComputedStyle {
        self.compute_child(None, context, inline)
    }

    /// [`compute`](Self::compute) for a child on which its parent sets
    /// `between`. These rules have no specificity in Tailwind's CSS: every
    /// rule of the child with the same importance comes after them.
    pub(crate) fn compute_child(
        &self,
        between: Option<&BetweenStyle>,
        context: &NodeContext,
        inline: &[Decl],
    ) -> ComputedStyle {
        let mut style = self.cascade(between, context.conditions(), context, inline);
        if self.relevant.contains(Conditions::MARKER) {
            let conditions = context.conditions().union(Conditions::MARKER);
            let marker = self.cascade(None, conditions, context, &[]);
            style.sets_inherited = true;
            style.list.get_or_insert_default().marker = Some(MarkerStyle::of(marker));
        }
        style
    }

    /// The cascade for a node, or with [`Conditions::MARKER`] in `active`
    /// for the markers of its list items.
    fn cascade(
        &self,
        between: Option<&BetweenStyle>,
        active: Conditions,
        context: &NodeContext,
        inline: &[Decl],
    ) -> ComputedStyle {
        let direction = context.direction;
        let mut cascade = Cascade::default();
        let from_parent = |important| {
            between
                .into_iter()
                .flat_map(move |between| between.declarations(important))
        };
        for decl in from_parent(false) {
            cascade.apply(&decl, Origin::Class, direction);
        }
        for decl in self.matching(&self.normal, active) {
            cascade.apply(decl, Origin::Class, direction);
        }
        for decl in inline {
            cascade.apply(decl, Origin::Inline, direction);
        }
        for decl in from_parent(true) {
            cascade.apply(&decl, Origin::Important, direction);
        }
        for decl in self.matching(&self.important, active) {
            cascade.apply(decl, Origin::Important, direction);
        }
        cascade.finish()
    }

    /// Declarations of the rules whose conditions hold, in cascade order.
    fn matching<'a>(
        &'a self,
        rules: &'a [Rule],
        active: Conditions,
    ) -> impl Iterator<Item = &'a Decl> {
        let of_marker = |conditions: Conditions| conditions.contains(Conditions::MARKER);
        rules
            .iter()
            .filter(move |rule| {
                active.contains(rule.conditions) && of_marker(active) == of_marker(rule.conditions)
            })
            .flat_map(|rule| {
                self.declarations
                    .get(rule.decls.clone())
                    .unwrap_or_default()
            })
    }
}

fn is_logical(decl: &Decl) -> bool {
    let logical_side = |side: &Side| matches!(side, Side::InlineStart | Side::InlineEnd);
    match decl {
        Decl::Padding(side, _)
        | Decl::Margin(side, _)
        | Decl::Inset(side, _)
        | Decl::BorderWidth(side, _)
        | Decl::BorderColor(side, _) => logical_side(side),
        Decl::Radius(corner, _) => matches!(
            corner,
            Corner::StartStart | Corner::StartEnd | Corner::EndEnd | Corner::EndStart
        ),
        _ => false,
    }
}
