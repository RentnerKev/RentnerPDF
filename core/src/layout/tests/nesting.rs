//! The work of measuring nested boxes grows with their number, not with a
//! power of their depth: every combination of layout modes and sizes that
//! asks a box for its size several times has to find the answers again, and
//! a document with too many queries stops looking at the content of the boxes
//! that get most of them. Other documents get the exact layout.
//!
//! The tests count measurements instead of taking the time.

use super::{Laid, lay_out, view};
use crate::layout::geometry::Layout;
use crate::layout::sizing::{BOX_QUERIES, DOCUMENT_QUERIES, LAYOUT_BUDGET, QUERY_LIMIT};

const MODES: [&str; 13] = [
    "",
    "flex",
    "flex items-start",
    "flex flex-wrap",
    "flex flex-col",
    "flex flex-col items-start",
    "flex flex-col flex-wrap",
    "flex flex-col flex-wrap items-center",
    "grid",
    "grid grid-cols-2",
    "grid grid-cols-[auto_1fr]",
    "grid grid-cols-[auto_1fr] items-start",
    "relative",
];

/// Combinations that each multiplied the work with every level once, or
/// that ask for sizes in several ways.
const SIZES: [&str; 24] = [
    "",
    "h-full",
    "h-1/2 flex-1",
    "w-1/2",
    "max-h-full p-px",
    "aspect-square",
    "aspect-video h-full",
    "aspect-video flex-1",
    "aspect-video h-1/2 min-h-fit",
    "aspect-[0.2] min-h-fit",
    "aspect-[auto_4/3] max-h-min w-fit h-1/2 min-w-1/2",
    "aspect-3/4 w-1/2 max-h-full",
    "aspect-square min-h-1/2 p-px",
    "aspect-square overflow-hidden",
    "min-w-fit",
    "max-w-fit min-w-min",
    "w-max max-w-fit",
    "w-fit h-1/2 max-h-max",
    "min-h-fit h-full",
    "max-h-fit flex-1",
    "max-h-fit h-1/2 flex-1",
    "min-w-max max-h-min p-px",
    "aspect-video max-w-max min-h-fit",
    "aspect-square h-full min-h-min",
];

const LENGTHS: [&str; 20] = [
    "h-full",
    "h-1/2",
    "h-20",
    "w-full",
    "w-1/2",
    "w-20",
    "w-fit",
    "w-min",
    "w-max",
    "flex-1",
    "grow",
    "shrink-0",
    "self-start",
    "self-stretch",
    "min-w-0",
    "min-h-1/2",
    "max-w-3/4",
    "max-h-full",
    "overflow-hidden",
    "p-2 m-1",
];

const RATIOS_AND_LIMITS: [&str; 15] = [
    "aspect-square",
    "aspect-video",
    "aspect-[0.2]",
    "aspect-[5]",
    "aspect-[auto_4/3]",
    "min-w-min",
    "min-w-fit",
    "max-w-max",
    "max-w-fit",
    "min-h-min",
    "min-h-fit",
    "min-h-max",
    "max-h-min",
    "max-h-fit",
    "max-h-max",
];

/// Levels that fit into a document, in the box around them and with a text
/// in the last one.
const DEEPEST: usize = 58;

/// What each level holds next to the level inside it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Level {
    Alone,
    WithText,
    /// In the cell of a table, next to a text.
    InTable,
    /// Between texts and boxes with sizes relative to the level.
    WithBoxes,
}

/// The xorshift generator, for the same documents in every run.
struct Random(u32);

impl Random {
    fn below(&mut self, count: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as usize % count
    }

    fn pick<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.below(values.len())]
    }
}

/// The document of `page` in the box around the levels.
fn document(content: &[String], footer: &str) -> String {
    let page = view("relative h-[300pt] w-[150pt]", content);
    format!(
        r#"{{"v":1,"pages":[{{"size":{{"width":200,"height":400}},"children":[{page}]{footer}}}]}}"#
    )
}

/// Lays out `json` with `queries` exact queries next to those for each box.
fn lay_out_with(json: &str, queries: usize) -> Laid {
    let limit = QUERY_LIMIT.replace(queries);
    let laid = lay_out(json);
    QUERY_LIMIT.set(limit);
    laid
}

/// The layout of every box of `json`, in tree order.
fn layouts(json: &str, queries: usize) -> Vec<Layout> {
    let laid = lay_out_with(json, queries);
    laid.tree.nodes.iter().map(|node| node.layout).collect()
}

/// Lays out `depth` levels of boxes that repeat `classes`, with no queries
/// but those for each box, and checks that the boxes are measured at most
/// twice as often as that on average. Work that doubles with every other
/// level takes more than a thousand times that.
fn assert_affordable(classes: &[String], depth: usize, level: Level) -> Laid {
    let text = r#"{"t":"text","text":"Some words"}"#;
    let mut boxes = 3;
    let nested = (0..depth).fold(text.to_owned(), |child, index| {
        let class = &classes[index % classes.len()];
        boxes += match level {
            Level::Alone => 1,
            Level::WithText | Level::InTable => 2,
            Level::WithBoxes => 7,
        };
        match level {
            Level::Alone => view(class, &[child]),
            Level::WithText => view(class, &[child, text.to_owned()]),
            Level::InTable if index % 4 == 3 => {
                boxes += 3;
                format!(
                    r#"{{"t":"table","children":[{{"t":"row","children":[{{"t":"cell","children":[{}]}},{{"t":"cell","children":[{text}]}}]}}]}}"#,
                    view(class, &[child])
                )
            }
            Level::InTable => view(class, &[child, text.to_owned()]),
            Level::WithBoxes => {
                let sized = view("w-1/2 h-full", &[text.to_owned()]);
                let others = [text.to_owned(), sized.clone(), child, sized, text.to_owned()];
                view(class, &others)
            }
        }
    });
    // Shown when the budget runs out.
    eprintln!("{level:?} {classes:?}");
    LAYOUT_BUDGET.set(2 * BOX_QUERIES * boxes);
    let laid = lay_out_with(&document(&[nested], ""), 0);
    LAYOUT_BUDGET.set(usize::MAX);
    for node in &laid.tree.nodes {
        let (location, size) = (node.layout.location, node.layout.size);
        for value in [location.x, location.y, size.width, size.height] {
            assert!(value.is_finite(), "{level:?} {classes:?}: {value}");
        }
    }
    laid
}

#[test]
fn one_kind_of_box_in_itself() {
    for mode in MODES {
        for size in SIZES {
            for level in [Level::Alone, Level::WithText] {
                assert_affordable(&[format!("{mode} {size}")], 50, level);
            }
        }
    }
}

/// Boxes without an aspect ratio or a limit from the content that ask for
/// the size of a child at many sizes, from a search that changed random
/// combinations of classes.
#[test]
fn boxes_without_ratios_or_content_limits() {
    let kinds: [&[&str]; 8] = [
        &[
            "grid h-1/2 flex-1",
            "flex flex-col flex-wrap h-full max-w-1/2",
        ],
        &["flex flex-col items-start h-3/4 grow border"],
        &["flex flex-col grow basis-20 shrink-0 px-1 w-fit h-3/4 my-auto -mt-1"],
        &["flex flex-col gap-2 grow w-fit min-h-1/2 max-h-1/2 -mt-1"],
        &["flex flex-col flex-wrap max-h-1/2 min-h-0 justify-between"],
        &["flex flex-col flex-wrap items-center h-1/2 grow basis-1/2 -mt-1 self-end"],
        &[
            "flex flex-col items-start shrink-0 grow h-1/2 max-w-1/2 gap-2 p-2 basis-0 -mt-1",
            "flex flex-col items-start max-h-1/2 p-px mt-auto min-h-full self-center min-w-20",
        ],
        &[
            "flex flex-col min-h-full basis-0 flex-auto w-max -mt-1 border",
            "flex flex-col flex-wrap flex-1 h-1/2 px-1 mt-auto max-w-3/4",
            "flex flex-col items-start self-stretch h-full max-w-1/2 w-min",
        ],
    ];
    for classes in kinds {
        let classes: Vec<_> = classes.iter().map(ToString::to_string).collect();
        assert_affordable(&classes, DEEPEST, Level::Alone);
        assert_affordable(&classes, DEEPEST, Level::WithText);
        assert_affordable(&classes, DEEPEST - 1, Level::WithBoxes);
    }
}

#[test]
fn kinds_of_boxes_in_turn() {
    let mut random = Random(1);
    for round in 0..600 {
        let classes: Vec<String> = (0..2 + round % 2)
            .map(|_| format!("{} {}", random.pick(&MODES), random.pick(&SIZES)))
            .collect();
        let level = random.pick(&[Level::Alone, Level::WithText]);
        assert_affordable(&classes, 50, level);
    }
}

#[test]
fn random_combinations_of_classes() {
    let mut random = Random(0x9E37_79B9);
    for _ in 0..1500 {
        let classes: Vec<String> = (0..=random.below(4))
            .map(|_| {
                let mut class = random.pick(&MODES).to_owned();
                let lengths = random.below(4);
                let others = 1 + random.below(2);
                for index in 0..lengths + others {
                    class.push(' ');
                    class.push_str(if index < lengths {
                        random.pick(&LENGTHS)
                    } else {
                        random.pick(&RATIOS_AND_LIMITS)
                    });
                }
                class
            })
            .collect();
        let level = random.pick(&[Level::Alone, Level::WithText, Level::InTable]);
        // Tables add two levels each to the document.
        let depth = if level == Level::InTable { 28 } else { 50 };
        assert_affordable(&classes, depth, level);
    }
}

/// Levels that ask for the size of a child hundreds of times, as `depth`,
/// the class of every level and what is before and after the level inside.
fn demanding_levels() -> [String; 4] {
    let text = || r#"{"t":"text","text":"Some words"}"#.to_owned();
    let sized = |class| view(class, &[text()]);
    let nested = |depth, class: &str, before: &[String], after: &[String]| {
        (0..depth).fold(text(), |child, _| {
            view(class, &[before, &[child], after].concat())
        })
    };
    let column = "flex flex-col items-start max-h-full min-h-0";
    [
        nested(
            9,
            "flex flex-col flex-wrap w-min h-3/4 border grow",
            &[sized("h-1/2")],
            &[view("flex h-full", &[sized(""), sized("")])],
        ),
        nested(
            11,
            "flex flex-col flex-wrap min-h-full p-2 m-1 border",
            &[sized("flex-1 h-full")],
            &[sized("grow w-1/2 min-h-1/2")],
        ),
        nested(12, column, &[], &[sized(column), sized(column)]),
        nested(
            14,
            "flex flex-col flex-wrap border p-2 m-1 flex-auto",
            &[text(), sized("w-1/2 h-full")],
            &[text(), sized("w-1/2 h-full")],
        ),
    ]
}

#[test]
fn affordable_layouts_are_exact() {
    let mut limited = 0;
    for (index, levels) in demanding_levels().into_iter().enumerate() {
        let json = document(&[levels], "");
        let exact = layouts(&json, usize::MAX);
        assert!(layouts(&json, DOCUMENT_QUERIES) == exact, "case {index}");
        limited += usize::from(layouts(&json, 0) != exact);
    }
    assert!(limited > 0, "the queries for each box are enough");
}

/// A footer with page numbers is laid out for each page.
#[test]
fn footers_share_the_queries_of_the_document() {
    let [levels, ..] = demanding_levels();
    let number = r#"{"t":"text","text":[{"t":"pageNumber"}]}"#;
    let footer = format!(
        r#","footer":{}"#,
        view("relative h-[100pt] w-[150pt]", &[levels, number.to_owned()])
    );
    let breaks = vec![view("break-before-page h-4", &[]); 12];
    let json = document(&breaks, &footer).replace("h-[300pt]", "");
    let exact = layouts(&json, usize::MAX);
    assert!(layouts(&json, DOCUMENT_QUERIES) == exact);
    // One layout for each page, and those before the pages are known.
    let laid = lay_out(&json);
    assert_eq!(laid.page_count(), 12);
    LAYOUT_BUDGET.set(2 * BOX_QUERIES * exact.len() * (laid.page_count() + 2));
    layouts(&json, 0);
    LAYOUT_BUDGET.set(usize::MAX);
}

/// A box can have only answers for the other axis when its measurements are
/// used up. It is measured once more then.
#[test]
fn boxes_with_content_never_count_as_empty() {
    for class in [
        "grid grid-cols-2 w-full min-w-min",
        "grid grid-cols-2 h-full w-1/2 min-w-min",
    ] {
        let laid = assert_affordable(&[class.to_owned()], DEEPEST, Level::Alone);
        for node in &laid.tree.nodes {
            let size = node.layout.size;
            assert!(size.width > 0.0 && size.height > 0.0, "{class}: {size:?}");
        }
    }
}

/// Where a box got as many measurements as it may, lengths still hold.
#[test]
fn boxes_keep_their_lengths_after_the_last_measurement() {
    let class = "aspect-video min-h-fit h-1/2";
    let laid = assert_affordable(&[class.to_owned()], 50, Level::WithText);
    let mut path = "pages[0].children[0]".to_owned();
    let mut outer = laid.tree.node(laid.node(&path)).layout.size;
    for _ in 0..50 {
        path.push_str(".children[0]");
        let node = laid.tree.node(laid.node(&path));
        let size = node.layout.size;
        // Half of the height around it, or as tall as its content.
        assert!(size.height >= outer.height / 2.0 - 0.01, "{path}: {size:?}");
        outer = size;
    }
}
