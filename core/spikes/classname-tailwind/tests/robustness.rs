#![allow(
    clippy::expect_used,
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

//! Deterministic smoke fuzzing until Phase 1 adds cargo-fuzz targets.

use rentnerpdf_spike_classname_tailwind::{
    Direction, GamutMapping, NodeContext, StyleEngine, Theme, ThemeCssOptions, ThemeOptions,
    parse_color, read_theme_css,
};

struct XorShift(u64);

impl XorShift {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn pick<'a>(&mut self, items: &[&'a str]) -> &'a str {
        items[(self.next() % items.len() as u64) as usize]
    }

    fn below(&mut self, bound: u64) -> u64 {
        self.next() % bound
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
    "-",
    "\t",
    "\u{0}",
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
    "--color-*:",
    "initial",
    "var(",
    "--theme(",
    ")",
    "/*",
    "*/",
    "'",
    "\"",
    ":root",
    ".rentner-pdf",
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
    "--*:",
    ",",
];

fn compose(rng: &mut XorShift, fragments: &[&str], max: u64) -> String {
    (0..rng.below(max)).map(|_| rng.pick(fragments)).collect()
}

#[test]
fn random_class_strings_never_panic() {
    let engine = StyleEngine::new(Theme::rentnerpdf_default(ThemeOptions::default()));
    let mut rng = XorShift(0x5eed_f00d_cafe_b0ba);
    let contexts = [
        NodeContext::default(),
        NodeContext::new(0, 3, Direction::Ltr),
        NodeContext::new(1, 3, Direction::Rtl),
    ];
    for _ in 0..8_000 {
        let classes = compose(&mut rng, CLASS_FRAGMENTS, 40);
        let resolved = engine.parse(&classes);
        for context in &contexts {
            let _ = resolved.resolve(context);
        }
        let _ = parse_color(&classes, GamutMapping::Css4);
    }
}

#[test]
fn random_theme_css_never_panics() {
    let base = Theme::tailwind_default(ThemeOptions::default());
    let mut rng = XorShift(0x0dd_ba11_f00d);
    for _ in 0..1_500 {
        let css = compose(&mut rng, CSS_FRAGMENTS, 60);
        let _ = read_theme_css(&css, &ThemeCssOptions::default());
        let _ = base.extend_with_css(&css, &ThemeCssOptions::default());
    }
}
