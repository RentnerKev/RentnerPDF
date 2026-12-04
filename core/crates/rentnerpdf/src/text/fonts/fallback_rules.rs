use std::cmp::Reverse;
use std::sync::Arc;

use icu_properties::props::Script;
use icu_properties::{PropertyNamesShortBorrowed, PropertyParser};

use crate::error::{Error, ErrorCode};
use crate::text::analysis::ScriptTag;

/// A list of registered families to try for one Unicode script and language range.
#[derive(Debug, Clone)]
pub struct FontFallbackRule {
    /// Unicode Script property short name such as `Hani` or `Arab`, case-insensitive.
    pub script: String,
    /// Case-insensitive BCP 47 prefix on a subtag boundary. For example, `ja`
    /// matches `ja-JP`. `None` applies to this script in every language.
    pub language: Option<String>,
    /// Family names in order. A family becomes eligible when it is registered.
    pub families: Vec<String>,
}

impl FontFallbackRule {
    /// Normalizes the keys once. A more specific matching language comes
    /// first, with configuration order breaking ties.
    pub(super) fn compile(mut rules: Vec<Self>) -> Result<Arc<[Self]>, Error> {
        let scripts = PropertyParser::<Script>::new();
        let names = PropertyNamesShortBorrowed::<Script>::new();
        for (index, rule) in rules.iter_mut().enumerate() {
            let invalid = |field: &str, message: &str| {
                Error::new(ErrorCode::InvalidDocument, message)
                    .at(format!("fontFallback[{index}].{field}"))
            };
            let script = &rule.script;
            let tag = scripts
                .get_loose(script)
                .filter(|_| script.len() == 4 && script.bytes().all(|c| c.is_ascii_alphabetic()))
                .and_then(|script| names.get_locale_script(script))
                .ok_or_else(|| {
                    invalid(
                        "script",
                        "expected a Unicode Script short name such as Hani",
                    )
                })?;
            rule.script = tag.as_str().to_owned();

            if let Some(language) = &rule.language
                && !is_language_range(language)
            {
                return Err(invalid(
                    "language",
                    "expected a language range such as ja or zh-Hant",
                ));
            }
            for (family_index, family) in rule.families.iter_mut().enumerate() {
                let name = family.trim();
                if name.is_empty() {
                    return Err(invalid(
                        &format!("families[{family_index}]"),
                        "expected a font family name",
                    ));
                }
                *family = name.to_ascii_lowercase();
            }
        }
        rules.sort_by_key(|rule| Reverse(rule.language.as_ref().map_or(0, String::len)));
        Ok(rules.into())
    }

    pub(super) fn matches(&self, script: ScriptTag, language: Option<&str>) -> bool {
        self.script.as_bytes() == script
            && self.language.as_deref().is_none_or(|range| {
                language.is_some_and(|tag| {
                    tag.get(..range.len())
                        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(range))
                        && matches!(tag.as_bytes().get(range.len()), None | Some(b'-'))
                })
            })
    }
}

/// A basic language range (RFC 4647 §2.1). A script-only rule covers all languages.
fn is_language_range(range: &str) -> bool {
    let mut subtags = range.split('-');
    subtags.next().is_some_and(|primary| {
        (1..=8).contains(&primary.len()) && primary.bytes().all(|c| c.is_ascii_alphabetic())
    }) && subtags.all(|subtag| {
        (1..=8).contains(&subtag.len()) && subtag.bytes().all(|c| c.is_ascii_alphanumeric())
    })
}
