//! Spike F prototype: a table-driven parser for Tailwind v4 `className`
//! strings with print semantics, a minimal `@theme` reader and CSS Color 4
//! conversion to sRGB. Not production code; see
//! `docs/planning/spikes/f-classname-tailwind.md`.

mod candidate;
mod class_list;
pub mod color;
mod engine;
mod limits;
mod style;
mod suggest;
pub mod support;
mod theme;
mod theme_css;
mod units;
mod utilities;
mod values;
mod variant;
mod warning;

pub use class_list::{ParsedClass, ResolvedClasses};
pub use color::{Color, GamutMapping, Rgba, parse_color};
pub use engine::StyleEngine;
pub use limits::Limits;
pub use style::*;
pub use theme::{FontSizeToken, Theme, ThemeFromCss, ThemeOptions, ThemeWarning};
pub use theme_css::{CssWarning, ThemeCss, ThemeCssOptions, ThemeOp, read_theme_css};
pub use units::{Dimension, Length, PT_PER_MM, PT_PER_PX, Unit, UnitContext, parse_dimension};
pub use values::{Quantity, eval_quantity};
pub use variant::{Conditions, NodeContext};
pub use warning::{ClassWarning, WarningCode};
