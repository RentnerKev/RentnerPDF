//! Deterministic smoke fuzzing of the class parser, the color parser and the
//! `@theme` reader; `theme_properties.rs` adds property tests for the reader
//! (07 – Security).

use super::{row, system};
use crate::style::color::parse_color;
use crate::style::decl::Direction;
use crate::style::inline::declarations;
use crate::style::theme::css::read_theme_css;
use crate::style::variant::NodeContext;

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        let index = usize::try_from(self.next() % items.len() as u64).unwrap_or(0);
        items.get(index).copied().unwrap_or_default()
    }

    fn compose(&mut self, fragments: &[&str], max: u64) -> String {
        (0..self.next() % max)
            .map(|_| self.pick(fragments))
            .collect()
    }
}

const CLASS_FRAGMENTS: &[&str] = &[
    "p-",
    "bg-",
    "text-",
    "w-",
    "grid-cols-",
    "border-",
    "rounded",
    "font-",
    "leading-",
    "[",
    "]",
    "(",
    ")",
    "--",
    ":",
    "!",
    "/",
    "-",
    "_",
    "0",
    "4",
    "1.5",
    "red-500",
    "brand",
    "calc(",
    "var(",
    "mm",
    "%",
    "odd:",
    "hover:",
    "print:",
    "rtl:",
    " ",
    "ä",
    "😀",
    "#",
    "oklch(",
    ",",
    "repeat(",
    "minmax(",
    "1fr",
    "auto",
    "full",
    "1/2",
    "infinity",
    "e",
    "\\_",
    "[orphans:",
    "color-mix(in oklab,",
    "transparent",
    "50",
    "px",
    "\t",
    "\u{0}",
    "--theme(",
    "1e39",
];

const CSS_FRAGMENTS: &[&str] = &[
    "@theme",
    "@theme default inline",
    "{",
    "}",
    ";",
    "--color-x:",
    "--spacing:",
    "--text-a:",
    "--text-a--line-height:",
    "initial",
    "var(",
    "--theme(",
    ")",
    "/*",
    "*/",
    "'",
    "\"",
    ":root",
    "@layer base",
    "@media print",
    "@import",
    "url(",
    "calc(",
    "oklch(50% 0.1 10)",
    "#fff",
    " ",
    "\n",
    "@keyframes x",
    "--rentner-a:",
    ",",
    "\\",
];

#[test]
fn random_class_strings_never_panic() {
    let system = system();
    let mut rng = XorShift(0x5eed_f00d_cafe_b0ba);
    let contexts = [
        NodeContext::default(),
        row(0, 3),
        NodeContext::new(1, 3, Direction::Rtl),
    ];
    for _ in 0..4_000 {
        let classes = rng.compose(CLASS_FRAGMENTS, 40);
        let list = system.class_list(&classes);
        for context in &contexts {
            let _ = list.resolve(context);
        }
        let _ = parse_color(&classes);
        let style = crate::ir::Style {
            color: Some(classes.clone()),
            padding: Some(crate::ir::StyleLength::Css(classes.clone())),
            grid_template_columns: Some(classes),
            ..crate::ir::Style::default()
        };
        let _ = declarations(&style, system.theme());
    }
}

#[test]
fn random_theme_css_never_panics() {
    let mut rng = XorShift(0x0dd_ba11_f00d);
    for _ in 0..1_500 {
        let css = rng.compose(CSS_FRAGMENTS, 60);
        let _ = read_theme_css(&css, &[".rentner-pdf"]);
    }
}
