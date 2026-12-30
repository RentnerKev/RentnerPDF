//! The support matrix (`docs/tailwind-support.md`), generated from the
//! utility and variant tables and the coverage of Tailwind's class list, so
//! the documentation cannot drift. The test fails when the committed file
//! differs; `bun run support-matrix:update` rewrites it
//! (`RENTNERPDF_UPDATE_SUPPORT_MATRIX=1`).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::path::PathBuf;

use super::coverage::{CLASSES, Support, entries, family, support};
use crate::style::StyleSystem;
use crate::style::gradient::GradientFunction;
use crate::style::utilities::{Emit, FUNCTIONAL, STATIC, UNSUPPORTED};
use crate::style::variant;

/// What a class does on paper.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Status {
    Rendered,
    /// Parsed without a warning; layout or paint does not apply it yet.
    Parsed,
    Unsupported,
    NoEffect,
}

const STATUSES: [(Status, &str); 4] = [
    (Status::Rendered, "Rendered"),
    (Status::Parsed, "Parsed, rendering planned"),
    (Status::Unsupported, "Unsupported, with advice"),
    (Status::NoEffect, "No effect on paper"),
];

fn status(system: &StyleSystem, class: &str) -> Status {
    match support(system, class) {
        Support::Supported
            if system
                .class_list(class)
                .decls()
                .all(|decl| decl.is_rendered()) =>
        {
            Status::Rendered
        }
        Support::Supported => Status::Parsed,
        Support::Unsupported => Status::Unsupported,
        Support::NoEffect => Status::NoEffect,
        Support::Unknown => panic!("`{class}` is unknown; see coverage.rs"),
    }
}

/// The accepted values of a functional utility. All of them render.
fn describe(emit: Emit) -> &'static str {
    match emit {
        Emit::Padding(_) | Emit::Gap | Emit::GapX | Emit::GapY => {
            "spacing scale (multiples of `--spacing`), `px`, `--spacing-*` keys, arbitrary lengths"
        }
        Emit::Margin(_) => "spacing scale, `px`, `auto`, `--spacing-*` keys, arbitrary lengths",
        Emit::Inset(_) => "spacing scale, fractions, `full`, `px`, `auto`, arbitrary lengths",
        Emit::Width | Emit::Height | Emit::Size | Emit::Basis => {
            "spacing scale, fractions, `full`, `auto`, `min`, `max`, `fit`, `--container-*`, arbitrary lengths"
        }
        Emit::MinWidth | Emit::MinHeight => {
            "spacing scale, fractions, `full`, `auto`, `min`, `max`, `fit`, `--container-*`, arbitrary lengths"
        }
        Emit::MaxWidth | Emit::MaxHeight => "like `w-*` without `auto`, plus `none`",
        Emit::Aspect => "`--aspect-*`, fractions (`aspect-3/2`), arbitrary ratios (`aspect-[4/3]`)",
        Emit::Background => "theme colors, `transparent`, `current`, arbitrary colors, `/opacity`",
        Emit::Gradient(GradientFunction::Linear) => {
            "`to-t`, `to-tr`, …, whole degrees, arbitrary directions, stops; `/oklch`, `/srgb`, `/longer`, …"
        }
        Emit::Gradient(GradientFunction::Radial) => {
            "bare, arbitrary shapes, positions and stops; `/oklch`, `/srgb`, `/longer`, …"
        }
        Emit::Gradient(GradientFunction::Conic) => {
            "bare, whole degrees, arbitrary angles, positions and stops; `/oklch`, `/srgb`, `/longer`, …"
        }
        Emit::GradientAlias => "`to-t`, `to-tr`, … like `bg-linear-to-*`",
        Emit::GradientStop(_) => {
            "theme colors, arbitrary colors, `/opacity`; positions as whole percentages or arbitrary lengths"
        }
        Emit::Text => {
            "`--text-*` sizes (with `/line-height`) or colors (with `/opacity`), arbitrary values"
        }
        Emit::Border(_) => {
            "bare (1px), integer px widths, arbitrary widths, colors with `/opacity`"
        }
        Emit::Space(_) => {
            "margins between the children: spacing scale, `px`, `--spacing-*` keys, arbitrary lengths"
        }
        Emit::DivideWidth(_) => {
            "lines between the children: bare (1px), integer px widths, arbitrary widths"
        }
        Emit::DivideColor => "colors with `/opacity`",
        Emit::Outline => "bare (1px), integer px widths, arbitrary widths, colors with `/opacity`",
        Emit::OutlineOffset => "integer px, arbitrary lengths",
        Emit::Decoration => {
            "integer px thickness, arbitrary lengths and percentages of the font size, colors with `/opacity`"
        }
        Emit::UnderlineOffset => {
            "integer px, arbitrary lengths and percentages of the font size, negative values"
        }
        Emit::Font => "`--font-weight-*`, `--font-*` families, arbitrary weight or family",
        Emit::FontStretch => {
            "keywords (`condensed`, …), 50%–200%, arbitrary; faces and the `wdth` axis"
        }
        Emit::Leading => "`--leading-*`, `none`, spacing scale, arbitrary",
        Emit::Tracking => "`--tracking-*`, arbitrary lengths",
        Emit::Indent => {
            "spacing scale, `px`, `--spacing-*` keys, arbitrary lengths and percentages"
        }
        Emit::Rounded(_) => "bare, `--radius-*`, `none`, `full`, arbitrary",
        Emit::GridCols | Emit::GridRows => {
            "count, `none`, arbitrary track lists (`[30mm_1fr_auto]`)"
        }
        Emit::ColSpan | Emit::RowSpan => "positive integer, `full`",
        Emit::ColStart | Emit::ColEnd | Emit::RowStart | Emit::RowEnd => "integer, `auto`",
        Emit::Flex => "non-negative number (`flex-1`), fraction (`flex-1/2`)",
        Emit::Grow | Emit::Shrink => "bare (1) or non-negative number",
        Emit::Order => "integer",
        Emit::Opacity => "0–100, arbitrary fraction or percent",
        Emit::Shadow(_) => {
            "bare, `--shadow-*` or `--inset-shadow-*` sizes, `none`, arbitrary shadows, colors; `/opacity`"
        }
        Emit::Ring(_) => "bare (1px), integer px widths, arbitrary widths, colors with `/opacity`",
        Emit::RingOffset => "integer px widths, arbitrary widths, colors with `/opacity`",
        Emit::Rotate => "whole degrees, `--rotate-*`, arbitrary angles",
        Emit::Scale(_) => "whole percentages, `--scale-*`, arbitrary factors and percentages",
        Emit::Skew(_) => "whole degrees, `--skew-*`, arbitrary angles",
        Emit::Translate(_) => {
            "spacing scale, fractions and `full` of the box itself, `px`, arbitrary lengths"
        }
        Emit::TransformOrigin => "`center`, sides and corners, arbitrary positions",
        Emit::BackgroundSize => {
            "arbitrary sizes (`[20mm]`, `[auto_50%]`), for the image of the `background` property"
        }
        Emit::BackgroundPosition => {
            "arbitrary positions (`[25%_75%]`, `[right_5mm_top_5mm]`), for the image of the `background` property"
        }
        Emit::Widows | Emit::Orphans => "positive integer (RentnerPDF print utility)",
        Emit::LineClamp => "positive integer, `none`",
        Emit::Columns => "number, `auto`, `--container-*` widths, arbitrary (`[60mm]`, `[2_60mm]`)",
        Emit::List => {
            "arbitrary markers (`[square]`, `[lower-alpha]`, `[upper-roman]`, `['→_']`, …), `--list-style-type-*` keys"
        }
    }
}

fn code_list<'a>(
    items: impl IntoIterator<Item = &'a str>,
    wrap: impl Fn(&str) -> String,
) -> String {
    items
        .into_iter()
        .map(|item| format!("`{}`", wrap(item)))
        .collect::<Vec<_>>()
        .join(", ")
}

/// A Markdown table cell: pipes and emphasis markers escaped.
fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('*', "\\*")
}

/// The matrix without the table padding `bun fmt` adds: cells trimmed and
/// separator rows shortened.
fn normalize(markdown: &str) -> String {
    markdown
        .lines()
        .map(|line| {
            if !line.starts_with('|') {
                return line.to_owned();
            }
            let collapsed = line.split_whitespace().collect::<Vec<_>>().join(" ");
            let mut out = String::with_capacity(collapsed.len());
            let mut dashes = 0usize;
            for character in collapsed.chars() {
                dashes = if character == '-' { dashes + 1 } else { 0 };
                if dashes <= 3 {
                    out.push(character);
                }
            }
            out
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn coverage_section(out: &mut String, system: &StyleSystem) {
    let header = CLASSES.lines().next().unwrap_or_default();
    let version = header
        .split_whitespace()
        .nth(3)
        .unwrap_or("unknown version");
    let mut totals: BTreeMap<Status, usize> = BTreeMap::new();
    let mut families: BTreeMap<&str, BTreeMap<Status, usize>> = BTreeMap::new();
    for class in entries(CLASSES) {
        let status = status(system, class);
        *totals.entry(status).or_default() += 1;
        *families
            .entry(family(class))
            .or_default()
            .entry(status)
            .or_default() += 1;
    }
    let all: usize = totals.values().sum();
    let _ = writeln!(out, "## Coverage of Tailwind CSS {version}\n");
    let _ = writeln!(
        out,
        "Every class Tailwind CSS IntelliSense suggests for Tailwind CSS {version} with `@rentnerkev/pdf/tailwind.css` ({all} classes, `fixtures/classname/tailwind-classes.txt`), as RentnerPDF classifies it. No class is unknown: each one renders, is parsed with rendering planned, or produces a warning with advice.\n"
    );
    out.push_str("| Status | Classes |\n| --- | --- |\n");
    for (status, label) in STATUSES {
        let _ = writeln!(
            out,
            "| {label} | {} |",
            totals.get(&status).copied().unwrap_or(0)
        );
    }
    out.push_str("\n### By family\n\nFamilies are the first part of the class name (`bg-red-500` → `bg`).\n\n");
    out.push_str("| Family | Rendered | Parsed | Unsupported | No effect |\n| --- | --- | --- | --- | --- |\n");
    for (name, counts) in &families {
        let count = |status: Status| match counts.get(&status).copied().unwrap_or(0) {
            0 => String::new(),
            count => count.to_string(),
        };
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} | {} |",
            cell(name),
            count(Status::Rendered),
            count(Status::Parsed),
            count(Status::Unsupported),
            count(Status::NoEffect)
        );
    }
    out.push('\n');
}

fn variants_section(out: &mut String) {
    out.push_str("## Variants\n\n");
    out.push_str("| Variants | On paper |\n| --- | --- |\n");
    let active: Vec<&str> = [
        "first", "last", "only", "odd", "even", "ltr", "rtl", "print", "marker",
    ]
    .into_iter()
    .filter(|name| matches!(variant::classify(name), variant::VariantKind::Active(_)))
    .collect();
    let _ = writeln!(
        out,
        "| {} | Active: sibling position (`first`, `last`, `only`, `odd`, `even`), direction (`ltr`, `rtl`); `print` always matches; `marker` styles the markers of list items. Stackable; variant rules follow base rules in Tailwind's order |",
        code_list(active, |name| format!("{name}:"))
    );
    let _ = writeln!(
        out,
        "| {} | Ignored with `IGNORED_VARIANT`: interactive states never occur on paper |",
        code_list(variant::INTERACTIVE.iter().copied(), |name| format!(
            "{name}:"
        ))
    );
    let _ = writeln!(
        out,
        "| {}, {} | Ignored with `IGNORED_VARIANT`: screen, media, responsive and container variants never match (maintainer decision, D-08) |",
        code_list(variant::SCREEN.iter().copied(), |name| format!("{name}:")),
        code_list(variant::SCREEN_PREFIXES.iter().copied(), |prefix| format!(
            "{prefix}*:"
        ))
    );
    let _ = writeln!(
        out,
        "| {} | Ignored with `IGNORED_VARIANT`: state variants never match |",
        code_list(variant::STATE_PREFIXES.iter().copied(), |prefix| format!(
            "{prefix}*:"
        ))
    );
    let _ = writeln!(
        out,
        "| {}, {} | `UNSUPPORTED_CLASS`: structural variants with a meaning on paper, not implemented yet |",
        code_list(variant::UNSUPPORTED.iter().copied(), |name| format!(
            "{name}:"
        )),
        code_list(
            variant::UNSUPPORTED_PREFIXES.iter().copied(),
            |prefix| format!("{prefix}*:")
        )
    );
    out.push('\n');
}

fn utilities_section(out: &mut String, system: &StyleSystem) {
    out.push_str("## Functional utilities\n\n");
    out.push_str("| Utility | Negative | Values | Status |\n| --- | --- | --- | --- |\n");
    for entry in FUNCTIONAL {
        let _ = writeln!(
            out,
            "| `{}-*` | {} | {} | rendered |",
            entry.root,
            if entry.negative { "yes" } else { "" },
            describe(entry.emit)
        );
    }
    let (rendered, parsed): (Vec<&str>, Vec<&str>) = STATIC
        .iter()
        .map(|entry| entry.name)
        .partition(|name| status(system, name) == Status::Rendered);
    let _ = writeln!(
        out,
        "\n## Static utilities\n\nRendered ({}): {}\n\nParsed, rendering planned ({}): {}\n",
        rendered.len(),
        code_list(rendered, str::to_owned),
        parsed.len(),
        code_list(parsed, str::to_owned)
    );
    out.push_str("## Recognized, not rendered\n\nThese Tailwind utilities produce a warning with the advice below and are ignored. `strict: true` turns `UNSUPPORTED_CLASS` into an error; `NO_EFFECT` stays a warning.\n\n");
    out.push_str("| Prefix | Warning | Advice |\n| --- | --- | --- |\n");
    for entry in UNSUPPORTED {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} |",
            entry.prefix,
            if entry.no_effect {
                "`NO_EFFECT`"
            } else {
                "`UNSUPPORTED_CLASS`"
            },
            cell(entry.advice)
        );
    }
    out.push('\n');
}

/// What partly supported and newly rendered classes do on paper: the
/// details a status cannot say. Every class listed must exist.
const NOTES: [(&[&str], &str); 28] = [
    (
        &["aspect-square", "aspect-video", "aspect-auto"],
        "The ratio is that of the border box and sets the side that `w-*`, `h-*` or the layout leaves automatic. Longer content makes the box taller, unless it has `min-h-0` or `overflow-hidden`; in a `flex-col` box, `max-w-*` limits that height too. A stretched flex item keeps its stretched height; `items-start` or `self-start` keeps the ratio. A grid item fills its column and is as tall as its ratio; with `mx-auto` or `w-fit` it is as tall as the row and as wide as its ratio. A box with its ratio moves to the next page whole. Tables, rows and cells have no ratio.",
    ),
    (
        &["overflow-hidden", "overflow-clip"],
        "Clip the content to the padding box, following rounded corners. A box split across pages clips each page's part.",
    ),
    (
        &[
            "rounded",
            "rounded-t",
            "rounded-tl",
            "rounded-s",
            "rounded-ss",
        ],
        "Round the background, the border and `overflow-hidden` clips; images are clipped to their rounded content box. Overlapping radii shrink as in CSS.",
    ),
    (
        &["border-dashed", "border-dotted", "border-double"],
        "Dashes and dots fit each side evenly, as in browsers; `border-double` needs a width of at least 3px (2.25pt), thinner borders are solid.",
    ),
    (
        &[
            "outline",
            "outline-dashed",
            "outline-red-500",
            "outline-offset-2",
        ],
        "Drawn around the border box, over the content and the boxes after it, without taking up space. Rounded corners grow with the offset; a negative offset moves the outline into the box. `overflow-hidden` of a box around it clips the outline. `outline-none` and `outline-hidden` remove it. The page itself has no outline.",
    ),
    (
        &[
            "shadow-md",
            "inset-shadow-sm",
            "ring-2",
            "inset-ring",
            "ring-offset-2",
        ],
        "Drawn around or inside of the box along its rounded corners, without taking up space. Shadows and rings add up as in Tailwind. A box split across pages has no shadow and no ring at the break, and the edge of the page cuts both off. Pages have none.",
    ),
    (
        &[
            "rotate-45",
            "scale-50",
            "translate-x-4",
            "skew-x-6",
            "origin-top-left",
        ],
        "Applied when the box is painted, as in CSS: the layout and the boxes around it stay the same, and links follow. A box split across pages is transformed on each page around the origin of its part there. Boxes keep their paint order. Pages and inline text have no transforms.",
    ),
    (
        &[
            "underline",
            "overline",
            "line-through",
            "decoration-red-500",
            "decoration-wavy",
            "decoration-2",
            "underline-offset-4",
        ],
        "The font specifies the position and thickness unless classes do; `decoration-auto` and `decoration-from-font` both stand for that. The lines reach into descendants with the color, style and thickness of the element that sets them, except into absolutely positioned ones; `no-underline` on a descendant does not remove them. A line without a class for its style, thickness or distance follows the font size of each word. `underline-offset-*` is inherited and applies to the underlines set below it. Lines are not interrupted at descenders, and are at least 0.25 pt thick.",
    ),
    (
        &[
            "justify-items-center",
            "justify-self-end",
            "place-items-center",
            "place-self-end",
        ],
        "Align items of a grid along the row, `place-*` also along the column; in flex containers, only the part along the cross axis applies, as in CSS. `justify-items-stretch` and `justify-self-stretch` also stretch images and boxes with an aspect ratio. Absolutely positioned children of a grid stay where their insets put them.",
    ),
    (
        &[
            "justify-center-safe",
            "items-end-safe",
            "self-center-safe",
            "place-content-center-safe",
        ],
        "Content that is larger than its container starts at the start of the container instead of reaching over that edge.",
    ),
    (
        &["invisible", "visible"],
        "`invisible` keeps the space of a box or an inline text and draws nothing of it: its text, tags, links, bookmarks and images are not in the PDF. `visible` shows a descendant again. On a page, `invisible` includes the background and the letterhead; form fields stay.",
    ),
    (
        &["indent-4", "-indent-4"],
        "Moves the first line of each paragraph in or out from the side it starts at. Lines after a line feed and the part of a paragraph on the next page are not indented. Descendants inherit the indent; `indent-0` resets it. A percentage takes the width of the paragraph.",
    ),
    (
        &["tabular-nums", "slashed-zero", "diagonal-fractions"],
        "OpenType features (`tnum`, `zero`, `frac`, …). Utilities of different groups combine and `normal-nums` resets them; fonts without a feature keep their default figures.",
    ),
    (
        &[
            "whitespace-normal",
            "whitespace-nowrap",
            "whitespace-pre",
            "whitespace-pre-wrap",
            "text-nowrap",
        ],
        "A line feed starts a new line by default, as with `whitespace-pre-line`; `whitespace-normal` and `whitespace-nowrap` turn it into a space, or remove it between Chinese or Japanese characters. Preserved tabs advance to the next multiple of eight characters since the last line feed. Between two inline runs, the nearest common ancestor decides whether the line may wrap.",
    ),
    (
        &["whitespace-break-spaces"],
        "Lays out like `whitespace-pre-wrap`: preserved spaces still hang at a line end and add no wrap opportunities between them.",
    ),
    (
        &["truncate", "text-ellipsis", "text-clip"],
        "`truncate` keeps the text on one line and ends it with `…` where it would leave the box. `text-ellipsis` does the same for every line that is too long and needs `overflow-hidden` or `overflow-clip`. On a box or a table cell, the classes apply to the text directly in it, unless that text sets its own. Text is cut in reading order between whole characters, and the PDF contains only the text that shows. Columns can be narrower than the text of truncated cells.",
    ),
    (
        &["line-clamp-3", "line-clamp-none"],
        "`line-clamp-<number>` keeps the given number of lines, 1 to 1000, and ends the last one with `…` if more text follows. On a box or a table cell, each text directly in it keeps that many lines. A single word that is too long for the line needs `text-ellipsis`, `break-all` or `wrap-anywhere` as well. `line-clamp-none` removes the limit.",
    ),
    (
        &["inline", "inline-block", "inline-flex", "inline-grid"],
        "Laid out as block-level boxes (`inline-flex` and `inline-grid` as flex and grid containers); boxes do not flow within a line yet. On inline text, `inline` is the default and the others give a `NO_EFFECT` warning.",
    ),
    (
        &["px-1", "mx-1", "border", "rounded-full"],
        "On inline text, which is a `Text` or `Link` inside of a `Text`, padding, borders, margins, rounded corners, shadows and rings make a label. The sides at the start and the end move the text, those at the top and the bottom do not change the height of the line. A label is open where a line ends, as with `box-decoration-slice`. Classes for a size, a place, a layout or line breaks have no effect there and give a `NO_EFFECT` warning.",
    ),
    (
        &["align-top", "align-middle", "align-bottom"],
        "Align the content of table cells (`Cell`, or `Row` for its cells). Other elements have no line to align in.",
    ),
    (
        &[
            "align-baseline",
            "align-text-top",
            "align-text-bottom",
            "align-sub",
            "align-super",
        ],
        "Table cells align at the top; baseline alignment is planned.",
    ),
    (
        &["columns-3", "columns-xs", "columns-auto"],
        "The content of a box, a text, a table cell or a page fills the columns of a page from the first to the last and goes on in the first column of the next page; at its end, the columns are balanced. `gap-*` and `gap-x-*` set the space between them, by default 1em. Flex and grid containers have no columns, as in CSS. Columns inside of columns give an `UNSUPPORTED_CLASS` warning.",
    ),
    (
        &[
            "list-disc",
            "list-decimal",
            "list-none",
            "list-inside",
            "list-outside",
            "marker:text-red-500",
        ],
        "Set the markers of the items (`role=\"listitem\"`) of a `View` with `role=\"list\"`, which numbers them from `start`. `list-outside`, the default, needs space for them, such as `pl-6` on the list. A list inside of a list has no markers without a class of its own, as with Tailwind's preflight, and items with `flex` or `grid` have none, as in CSS. `marker:*` takes a color, fonts and a line height, on an item or around it. Without an item that takes the marker, there is a `NO_EFFECT` warning.",
    ),
    (
        &[
            "space-y-4",
            "-space-x-2",
            "space-x-reverse",
            "divide-y",
            "divide-dashed",
            "divide-gray-200",
        ],
        "Apply to every child but the last, also to hidden ones, as in Tailwind CSS v4; a margin or border class of the child wins. Fragments, lists and components count with the nodes they render. `space-x-*` and `divide-x` follow the text direction. `divide-*` on a table draws lines between all of its rows, on a row between its cells. `space-*` has no effect there, and neither have any effect on a text without inline runs, an image or an SVG: a `NO_EFFECT` warning. Between inline runs, they give an `UNSUPPORTED_CLASS` warning.",
    ),
    (
        &["border-collapse", "border-separate"],
        "Apply to a `Table`; on other elements, they give an `UNSUPPORTED_CLASS` warning. With `border-collapse`, neighbors share one line, and the CSS rules decide whose border it is: `border-hidden` leaves none, then the wider one wins, `border-double` over solid, dashed and dotted, and cells over rows over the table. Gaps and the padding of the table and its rows do not apply, and `rounded-*` rounds only backgrounds. `border-separate` is the default.",
    ),
    (
        &[
            "break-before-column",
            "break-after-column",
            "break-inside-avoid-column",
        ],
        "Apply in a box with `columns-*`. The other `break-*` classes, `widows-*` and `orphans-*` apply to its columns as they do to pages; after the last column, the content goes on on the next page.",
    ),
    (
        &[
            "break-before-left",
            "break-before-right",
            "break-after-left",
            "break-after-right",
        ],
        "Left pages have even numbers in the document, right pages odd ones. When the next page is of the other side, a blank page comes first: it counts and has the header, footer, background and letterhead of the page before it, but no `first` or `last` variant. The document never starts with a blank page.",
    ),
    (
        &[
            "min-w-min",
            "min-w-max",
            "min-w-fit",
            "max-w-min",
            "min-h-fit",
            "max-h-max",
        ],
        "The limit is the size the content has without the size classes of the box itself. As a height, `min`, `max` and `fit` all are the height of the content; in a box with an `aspect-*` class, that is the height from the ratio. For an image they are its natural size, or what follows from its other side.",
    ),
];

fn notes_section(out: &mut String, system: &StyleSystem) {
    out.push_str("## Notes\n\nWhat these classes do on paper where the status alone does not say it. Related classes of the same family behave alike (`rounded-*`, `min-h-*`, …).\n\n");
    out.push_str("| Classes | On paper |\n| --- | --- |\n");
    for (classes, note) in NOTES {
        for class in classes {
            assert!(
                matches!(support(system, class), Support::Supported),
                "the note names `{class}`, which is not a supported class"
            );
        }
        let _ = writeln!(
            out,
            "| {} | {} |",
            code_list(classes.iter().copied(), str::to_owned),
            note
        );
    }
    out.push('\n');
}

fn matrix() -> String {
    let system = StyleSystem::new();
    let mut out = String::from(
        "# Tailwind support matrix\n\n\
         <!-- Generated by `bun run support-matrix:update` from core/src/style; do not edit. CI fails when it drifts. -->\n\n\
         RentnerPDF parses `className` with Tailwind CSS v4 semantics in Rust (D-08): units like the browser (`px` = 0.75 pt, `rem` = root font size), print units everywhere (`w-[42mm]`), arbitrary values and properties, `/opacity` and other modifiers, important (`p-4!`), negative values and \"last class wins\" per property, as with `tailwind-merge`. Theme tokens come from Tailwind's default theme, `@rentnerkev/pdf/tailwind.css` and the app theme (`themeFromCss()`, D-22).\n\n\
         Status of a class:\n\n\
         - **Rendered:** layout and paint apply it.\n\
         - **Parsed, rendering planned:** accepted without a warning and part of the cascade, but layout or paint does not show its effect yet (`break-spaces`, text overflow, inline-level boxes, baseline alignment in table cells; see Notes).\n\
         - **Unsupported, with advice:** a `UNSUPPORTED_CLASS` warning names an alternative; `strict` makes it an error.\n\
         - **No effect on paper:** a `NO_EFFECT` warning; never an error.\n\n",
    );
    coverage_section(&mut out, &system);
    variants_section(&mut out);
    utilities_section(&mut out, &system);
    notes_section(&mut out, &system);
    out.push_str("## RentnerPDF print utilities\n\n`keep-with-next` (an alias of `break-after-avoid`), `widows-*`, `orphans-*` and `repeat-header`, registered for IntelliSense and browsers by `@rentnerkev/pdf/tailwind.css` and for tailwind-merge by `rentnerPdfMergeConfig` from `@rentnerkev/pdf`, next to Tailwind's `break-before-*`, `break-after-*`, `break-inside-*` and `hyphens-*`. Arbitrary properties of the same kind work too: `[orphans:3]`, `[break-inside:avoid]`.\n");
    out
}

fn matrix_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../docs/tailwind-support.md")
}

#[test]
fn word_breaking_utilities_render() {
    let system = StyleSystem::new();
    for class in [
        "break-all",
        "break-normal",
        "break-keep",
        "break-words",
        "wrap-normal",
        "wrap-break-word",
        "wrap-anywhere",
    ] {
        assert_eq!(status(&system, class), Status::Rendered, "{class}");
    }
}

#[test]
fn white_space_utilities_render() {
    let system = StyleSystem::new();
    for class in [
        "whitespace-normal",
        "whitespace-nowrap",
        "whitespace-pre",
        "whitespace-pre-line",
        "whitespace-pre-wrap",
        "text-wrap",
        "text-nowrap",
    ] {
        assert_eq!(status(&system, class), Status::Rendered, "{class}");
    }
    assert_eq!(
        status(&system, "whitespace-break-spaces"),
        Status::Parsed,
        "whitespace-break-spaces"
    );
}

#[test]
fn truncation_utilities_render() {
    let system = StyleSystem::new();
    for class in [
        "truncate",
        "text-ellipsis",
        "text-clip",
        "line-clamp-1",
        "line-clamp-6",
        "line-clamp-[12]",
        "line-clamp-none",
    ] {
        assert_eq!(status(&system, class), Status::Rendered, "{class}");
    }
}

#[test]
fn the_support_matrix_is_up_to_date() {
    let generated = matrix();
    let path = matrix_path();
    if std::env::var_os("RENTNERPDF_UPDATE_SUPPORT_MATRIX").is_some() {
        std::fs::write(&path, &generated).expect("write the support matrix");
        return;
    }
    let committed = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        normalize(&committed) == normalize(&generated),
        "docs/tailwind-support.md is out of date; run `bun run support-matrix:update`"
    );
}
