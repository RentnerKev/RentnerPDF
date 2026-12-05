use serde::Deserialize;

/// One interactive widget, positioned on a physical output page after pagination.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(tag = "type", rename_all = "camelCase", deny_unknown_fields)]
pub enum FormField {
    /// Single-line editable text. The initial value is also the reset value.
    Text {
        name: String,
        label: String,
        page: u32,
        rect: FormRect,
        #[serde(default)]
        #[cfg_attr(feature = "typescript", ts(as = "Option<String>", optional))]
        value: String,
    },
    /// A two-state checkbox. Its initial state is also the reset state.
    Checkbox {
        name: String,
        label: String,
        page: u32,
        rect: FormRect,
        #[serde(default)]
        #[cfg_attr(feature = "typescript", ts(as = "Option<bool>", optional))]
        checked: bool,
    },
}

impl FormField {
    pub(crate) fn placement(&self) -> (&str, &str, u32, FormRect) {
        match self {
            Self::Text {
                name,
                label,
                page,
                rect,
                ..
            }
            | Self::Checkbox {
                name,
                label,
                page,
                rect,
                ..
            } => (name, label, *page, *rect),
        }
    }
}

/// Rectangle in PDF points measured from the top left of the physical page.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
#[serde(deny_unknown_fields)]
pub struct FormRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}
