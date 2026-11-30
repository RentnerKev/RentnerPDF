//! Parsing a whole `className` string and the cascade that turns it into
//! a [`ComputedStyle`] for a concrete node.

use std::sync::{Arc, OnceLock};

use crate::candidate::{Base, CandidateError, parse_candidate};
use crate::limits::Limits;
use crate::style::{Cascade, ComputedStyle, Corner, Decl, Side};
use crate::suggest::suggest;
use crate::theme::Theme;
use crate::utilities::{Registry, UtilityError, unsupported};
use crate::variant::{Conditions, NodeContext, VariantKind, classify};
use crate::warning::{ClassWarning, WarningCode};

/// Arbitrary properties allowed in `[property:value]` form; each maps to the
/// equivalent utility so values are validated by the same tables.
const SAFE_ARBITRARY_PROPERTIES: &[&str] = &[
    "orphans",
    "widows",
    "break-before",
    "break-after",
    "break-inside",
    "hyphens",
];

/// One class token after parsing; cacheable per token.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedClass {
    conditions: Conditions,
    important: bool,
    decls: Vec<Decl>,
    warning: Option<ClassWarning>,
}

impl ParsedClass {
    fn dropped(
        class: &str,
        code: WarningCode,
        message: String,
        suggestion: Option<String>,
    ) -> Self {
        Self {
            conditions: Conditions::NONE,
            important: false,
            decls: Vec::new(),
            warning: Some(ClassWarning {
                class: class.into(),
                code,
                message,
                suggestion,
            }),
        }
    }

    #[must_use]
    pub fn warning(&self) -> Option<&ClassWarning> {
        self.warning.as_ref()
    }
}

pub(crate) fn parse_class(
    token: &str,
    registry: &Registry,
    theme: &Theme,
    limits: &Limits,
) -> ParsedClass {
    if token.len() > limits.max_class_bytes {
        return ParsedClass::dropped(
            &token.chars().take(64).collect::<String>(),
            WarningCode::LimitExceeded,
            format!("class longer than {} bytes", limits.max_class_bytes),
            None,
        );
    }
    let candidate = match parse_candidate(token, limits.max_variants) {
        Ok(candidate) => candidate,
        Err(CandidateError::TooManyVariants) => {
            return ParsedClass::dropped(
                token,
                WarningCode::LimitExceeded,
                format!("more than {} variants", limits.max_variants),
                None,
            );
        }
        Err(CandidateError::Empty | CandidateError::Unbalanced) => {
            return ParsedClass::dropped(
                token,
                WarningCode::UnknownClass,
                "malformed class".into(),
                None,
            );
        }
    };
    let mut conditions = Conditions::NONE;
    for variant in &candidate.variants {
        match classify(variant) {
            VariantKind::Active(variant_conditions) => {
                conditions = conditions.union(variant_conditions)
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
                    WarningCode::UnsupportedVariant,
                    format!("variant `{variant}:` is not supported"),
                    None,
                );
            }
        }
    }
    let resolved = match &candidate.base {
        Base::Utility(name) => registry
            .resolve(name, candidate.negative, theme, limits)
            .map_err(|error| failure(token, name, error, registry, theme)),
        Base::ArbitraryProperty { property, value } => {
            if SAFE_ARBITRARY_PROPERTIES.contains(property) {
                let utility = format!("{property}-{}", value.trim());
                registry
                    .resolve(&utility, false, theme, limits)
                    .map_err(|_| {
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
                    format!("arbitrary property `{property}` is not in the safe subset"),
                    None,
                ))
            }
        }
    };
    match resolved {
        Ok(decls) => ParsedClass {
            conditions,
            important: candidate.important,
            decls,
            warning: None,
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
        return ParsedClass::dropped(token, code, entry.advice.to_owned(), None);
    }
    match error {
        UtilityError::NotFound => ParsedClass::dropped(
            token,
            WarningCode::UnknownClass,
            "unknown class".into(),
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
    decls: Vec<Decl>,
}

/// A parsed class list. Cheap to share; [`ResolvedClasses::resolve`] memoizes
/// the computed style per relevant node context.
#[derive(Debug)]
pub struct ResolvedClasses {
    normal: Vec<Rule>,
    important: Vec<Rule>,
    warnings: Vec<ClassWarning>,
    /// Sibling conditions any rule depends on.
    relevant: Conditions,
    uses_direction: bool,
    memo: Box<[OnceLock<Arc<ComputedStyle>>]>,
}

const SIBLING_BITS: [Conditions; 5] = [
    Conditions::FIRST,
    Conditions::LAST,
    Conditions::ONLY,
    Conditions::ODD,
    Conditions::EVEN,
];

impl ResolvedClasses {
    pub(crate) fn assemble<'p>(
        classes: impl IntoIterator<Item = &'p ParsedClass>,
        extra: Vec<ClassWarning>,
    ) -> Self {
        let mut normal = Vec::new();
        let mut important = Vec::new();
        let mut warnings = extra;
        for class in classes {
            if let Some(warning) = &class.warning {
                warnings.push(warning.clone());
            }
            if class.decls.is_empty() {
                continue;
            }
            let rule = Rule {
                conditions: class.conditions,
                decls: class.decls.clone(),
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
            || all_rules().flat_map(|rule| &rule.decls).any(is_logical);
        let sibling_bits = SIBLING_BITS
            .iter()
            .filter(|bit| relevant.contains(**bit))
            .count();
        let memo_len = 1usize << (sibling_bits + usize::from(uses_direction));
        Self {
            normal,
            important,
            warnings,
            relevant,
            uses_direction,
            memo: (0..memo_len).map(|_| OnceLock::new()).collect(),
        }
    }

    #[must_use]
    pub fn warnings(&self) -> &[ClassWarning] {
        &self.warnings
    }

    /// `true` when the result depends on sibling position or direction.
    #[must_use]
    pub fn is_contextual(&self) -> bool {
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

    /// Computed style for `context`, shared between nodes with the same relevant context.
    #[must_use]
    pub fn resolve(&self, context: &NodeContext) -> Arc<ComputedStyle> {
        let index = self.memo_index(context.conditions());
        match self.memo.get(index) {
            Some(slot) => Arc::clone(slot.get_or_init(|| Arc::new(self.compute(context)))),
            None => Arc::new(self.compute(context)),
        }
    }

    /// Computes without memoization: normal rules, then `!important` rules.
    #[must_use]
    pub fn compute(&self, context: &NodeContext) -> ComputedStyle {
        let active = context.conditions();
        let mut cascade = Cascade::default();
        for rule in self.normal.iter().chain(&self.important) {
            if active.contains(rule.conditions) {
                for decl in &rule.decls {
                    cascade.apply(decl, context.direction);
                }
            }
        }
        cascade.finish()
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

/// Splits a class string into tokens, applying size and count limits.
pub(crate) fn tokenize<'a>(
    class_list: &'a str,
    limits: &Limits,
) -> (Vec<&'a str>, Vec<ClassWarning>) {
    let mut warnings = Vec::new();
    let mut text = class_list;
    if text.len() > limits.max_class_list_bytes {
        let mut end = limits.max_class_list_bytes;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text = text.get(..end).unwrap_or_default();
        // Drop a token that the cut split in two.
        if let Some(last_space) = text.rfind(char::is_whitespace) {
            text = text.get(..last_space).unwrap_or_default();
        }
        warnings.push(limit_warning(format!(
            "className longer than {} bytes was truncated",
            limits.max_class_list_bytes
        )));
    }
    let mut tokens: Vec<&str> = text.split_whitespace().collect();
    if tokens.len() > limits.max_classes {
        tokens.truncate(limits.max_classes);
        warnings.push(limit_warning(format!(
            "only the first {} classes are used",
            limits.max_classes
        )));
    }
    (tokens, warnings)
}

fn limit_warning(message: String) -> ClassWarning {
    ClassWarning {
        class: "".into(),
        code: WarningCode::LimitExceeded,
        message,
        suggestion: None,
    }
}
