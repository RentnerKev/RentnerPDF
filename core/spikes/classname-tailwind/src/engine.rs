//! Engine-scoped parsing with interning caches (docs/planning/05-api.md, D-08).

use std::collections::HashMap;
use std::sync::{Arc, RwLock, RwLockReadGuard, RwLockWriteGuard};

use crate::class_list::{ParsedClass, ResolvedClasses, parse_class, tokenize};
use crate::limits::Limits;
use crate::theme::Theme;
use crate::utilities::Registry;

/// Parses class strings against one theme. Caches are bounded and per engine.
#[derive(Debug)]
pub struct StyleEngine {
    theme: Theme,
    registry: Registry,
    limits: Limits,
    lists: RwLock<HashMap<Box<str>, Arc<ResolvedClasses>>>,
    tokens: RwLock<HashMap<Box<str>, Arc<ParsedClass>>>,
}

fn read<T>(lock: &RwLock<T>) -> RwLockReadGuard<'_, T> {
    // A panic while holding the lock cannot leave a half-written map entry
    // behind (inserts are single calls), so a poisoned cache is still usable.
    lock.read()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn write<T>(lock: &RwLock<T>) -> RwLockWriteGuard<'_, T> {
    lock.write()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl StyleEngine {
    #[must_use]
    pub fn new(theme: Theme) -> Self {
        let limits = theme.options().limits;
        Self {
            theme,
            registry: Registry::default(),
            limits,
            lists: RwLock::default(),
            tokens: RwLock::default(),
        }
    }

    #[must_use]
    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// Parses without any cache (baseline for measurements).
    #[must_use]
    pub fn parse_uncached(&self, class_list: &str) -> ResolvedClasses {
        let (tokens, warnings) = tokenize(class_list, &self.limits);
        let parsed: Vec<ParsedClass> = tokens
            .iter()
            .map(|token| parse_class(token, &self.registry, &self.theme, &self.limits))
            .collect();
        ResolvedClasses::assemble(&parsed, warnings)
    }

    /// Parses with a per-token cache: helps when `cn()` produces many
    /// different combinations of the same classes.
    #[must_use]
    pub fn parse_token_cached(&self, class_list: &str) -> ResolvedClasses {
        let (tokens, warnings) = tokenize(class_list, &self.limits);
        let parsed: Vec<Arc<ParsedClass>> = tokens.iter().map(|token| self.token(token)).collect();
        ResolvedClasses::assemble(parsed.iter().map(AsRef::as_ref), warnings)
    }

    fn token(&self, token: &str) -> Arc<ParsedClass> {
        if let Some(parsed) = read(&self.tokens).get(token) {
            return Arc::clone(parsed);
        }
        let parsed = Arc::new(parse_class(
            token,
            &self.registry,
            &self.theme,
            &self.limits,
        ));
        let mut cache = write(&self.tokens);
        if cache.len() < self.limits.max_cached_class_lists {
            cache.insert(token.into(), Arc::clone(&parsed));
        }
        parsed
    }

    /// Parses with the whole-string cache: repeated templates (10,000 table
    /// rows with the same classes) pay the parse cost once.
    #[must_use]
    pub fn parse(&self, class_list: &str) -> Arc<ResolvedClasses> {
        if let Some(resolved) = read(&self.lists).get(class_list) {
            return Arc::clone(resolved);
        }
        let resolved = Arc::new(self.parse_token_cached(class_list));
        let mut cache = write(&self.lists);
        if cache.len() < self.limits.max_cached_class_lists {
            cache.insert(class_list.into(), Arc::clone(&resolved));
        }
        resolved
    }

    #[must_use]
    pub fn cached_class_lists(&self) -> usize {
        read(&self.lists).len()
    }

    pub fn clear_caches(&self) {
        write(&self.lists).clear();
        write(&self.tokens).clear();
    }
}
