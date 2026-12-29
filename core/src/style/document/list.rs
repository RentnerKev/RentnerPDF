//! The numbers and markers of list items.
//!
//! A `View` with `role="list"` numbers the items inside of it, `View`s and
//! `Text`s with `role="listitem"`. As in CSS, only a block is an item with a
//! marker: one with `flex` or `grid` shows its content alone and is not
//! counted, and an item without a marker (`list-none`) still counts.

use std::fmt::Display as Path;

use super::inherited::{Inherited, TextSizes};
use super::pools::{ComputedId, ListMarkerId};
use super::{Styler, Warning, WarningCode};
use crate::error::Error;
use crate::ir::ViewNode;
use crate::style::decl::Display;
use crate::style::list::{ListMarker, ListStyleType};

const LIST: &str = "list";
const ITEM: &str = "listitem";

/// Whether the role of a node makes it a list.
pub(super) fn is_list(role: Option<&str>) -> bool {
    role == Some(LIST)
}

impl Styler<'_> {
    /// Starts the numbers of `view` if it is a list; returns whether it is.
    pub(super) fn open_list(&mut self, view: &ViewNode, path: &dyn Path) -> Result<bool, Error> {
        let is_list = is_list(view.role.as_deref());
        if is_list {
            self.lists.push(i64::from(view.start.unwrap_or(1)));
        } else if view.start.is_some() {
            let message =
                "`start` has no effect here: only a View with `role=\"list\"` numbers its items";
            self.report(Warning::new(WarningCode::NoEffect, message), "start", path)?;
        }
        Ok(is_list)
    }

    /// The marker of a node with the role `role`, if it is an item that has
    /// one. Counts the item.
    pub(super) fn list_marker(
        &mut self,
        role: Option<&str>,
        style: ComputedId,
        inherited: &Inherited,
        path: &dyn Path,
    ) -> Result<Option<ListMarkerId>, Error> {
        if role != Some(ITEM) {
            return Ok(None);
        }
        let display = self.styles.pools.computed(style).display;
        let is_block = !matches!(
            display,
            Some(
                Display::Flex
                    | Display::InlineFlex
                    | Display::Grid
                    | Display::InlineGrid
                    | Display::None
            )
        );
        let is_hidden = self.in_hidden || display == Some(Display::None);
        if is_hidden && !self.lists.is_empty() {
            // It would take the marker if it was shown.
            self.marked_items += 1;
        }
        let is_shown = is_block && !is_hidden;
        let Some(next) = self.lists.last_mut().filter(|_| is_shown) else {
            return Ok(None);
        };
        let ordinal = *next;
        *next = ordinal.saturating_add(1);
        let list = inherited.list.as_deref();
        let Some(list) = list.filter(|list| list.kind != ListStyleType::None) else {
            return Ok(None);
        };
        self.marked_items += 1;
        let Some(content) = list.kind.content(ordinal) else {
            return Ok(None);
        };
        if let Some(marker) = &list.marker {
            let sizes = TextSizes::of(&marker.text(), inherited);
            self.check_text_size(inherited, sizes, path)?;
        }
        let text = self.styles.text(&inherited.list_marker())?;
        let marker = ListMarker {
            content,
            position: list.position,
            kind: list.kind.clone(),
            is_fallback: list.kind.is_fallback(ordinal),
            text,
        };
        self.styles.add_marker(marker).map(Some)
    }

    /// Styles with `style` what is in a box with the style `parent`. In a
    /// hidden box, items are not counted.
    pub(super) fn inside<T>(
        &mut self,
        parent: ComputedId,
        style: impl FnOnce(&mut Self) -> T,
    ) -> T {
        let is_hidden = self.styles.pools.computed(parent).display == Some(Display::None);
        let outer = self.in_hidden;
        self.in_hidden |= is_hidden;
        let result = style(self);
        self.in_hidden = outer;
        result
    }

    /// Reports a marker that the node with the style `style` sets while no
    /// item in it takes it; `before` counts the items with one before the
    /// node.
    pub(super) fn check_list(
        &mut self,
        style: ComputedId,
        before: usize,
        path: &dyn Path,
    ) -> Result<(), Error> {
        if self.marked_items > before {
            return Ok(());
        }
        let kind = self.styles.pools.computed(style).list.as_ref();
        let kind = kind.and_then(|list| list.kind.as_ref());
        if kind.is_none_or(|kind| *kind == ListStyleType::None) {
            return Ok(());
        }
        let message = "the list marker has no effect: no item takes it; set it on a View with `role=\"list\"`, around items with `role=\"listitem\"` and without `flex` or `grid`";
        self.report(Warning::new(WarningCode::NoEffect, message), LIST, path)
    }
}
