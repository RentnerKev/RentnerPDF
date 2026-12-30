//! Notes: comments that readers show as an icon on the page.

use crate::decode::wire::wire_struct;

/// A comment that readers show as an icon and open with a click. It takes no
/// space, so it does not change the layout.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NoteNode {
    /// Plain text; `\n` starts a new line.
    pub text: String,
    /// The title above the text, often the name of the author.
    pub title: Option<String>,
    /// The color of the icon: a CSS color without transparency, for example
    /// `gold` or `#fde68a`. Default is a yellow.
    pub color: Option<String>,
    /// Date of the last change, in the form of `meta.creationDate`. There is
    /// no default, so the same input always gives the same bytes.
    pub date: Option<String>,
}

wire_struct!(NoteNode {
    text: "text" => required,
    title: "title" => optional,
    color: "color" => optional,
    date: "date" => optional,
});
