use crate::decode::wire::{ReadError, ReadJson, Reader, wire_keyword, wire_struct};

/// One interactive widget, positioned on a physical output page after pagination.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(
    feature = "typescript",
    derive(ts_rs::TS),
    ts(tag = "type", rename_all = "camelCase")
)]
pub enum FormField {
    /// Single-line editable text. The initial value is also the reset value.
    Text {
        name: String,
        label: String,
        page: u32,
        rect: FormRect,
        #[cfg_attr(feature = "typescript", ts(as = "Option<String>", optional))]
        value: String,
    },
    /// A two-state checkbox. Its initial state is also the reset state.
    Checkbox {
        name: String,
        label: String,
        page: u32,
        rect: FormRect,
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
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "typescript", derive(ts_rs::TS))]
pub struct FormRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

wire_struct!(FormRect {
    x: "x" => required,
    y: "y" => required,
    width: "width" => required,
    height: "height" => required,
});

enum FormKind {
    Text,
    Checkbox,
}

wire_keyword!(FormKind {
    "text" => Text,
    "checkbox" => Checkbox,
});

struct TextField {
    name: String,
    label: String,
    page: u32,
    rect: FormRect,
    value: String,
}

wire_struct!(TextField {
    name: "name" => required,
    label: "label" => required,
    page: "page" => required,
    rect: "rect" => required,
    value: "value" => default,
});

struct CheckboxField {
    name: String,
    label: String,
    page: u32,
    rect: FormRect,
    checked: bool,
}

wire_struct!(CheckboxField {
    name: "name" => required,
    label: "label" => required,
    page: "page" => required,
    rect: "rect" => required,
    checked: "checked" => default,
});

impl ReadJson for FormField {
    fn read(reader: &mut Reader<'_>) -> Result<Self, ReadError> {
        super::tagged::read_buffered(reader, "type", |kind: FormKind, payload| {
            Ok(match kind {
                FormKind::Text => {
                    let TextField {
                        name,
                        label,
                        page,
                        rect,
                        value,
                    } = payload.read()?;
                    Self::Text {
                        name,
                        label,
                        page,
                        rect,
                        value,
                    }
                }
                FormKind::Checkbox => {
                    let CheckboxField {
                        name,
                        label,
                        page,
                        rect,
                        checked,
                    } = payload.read()?;
                    Self::Checkbox {
                        name,
                        label,
                        page,
                        rect,
                        checked,
                    }
                }
            })
        })
    }
}
