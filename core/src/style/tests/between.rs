//! `space-*` and `divide-*`: which children they style, what the classes of
//! a child replace, and where they are reported.

use super::{app_system, hex, issue, row, style, system};
use crate::decode::decode;
use crate::limits::Limits;
use crate::style::computed::ComputedStyle;
use crate::style::decl::{BorderStyle, Direction, LengthOrAuto};
use crate::style::units::Length;
use crate::style::variant::NodeContext;
use crate::style::{DocumentStyles, Edges, style_document};
use crate::warning::{Warning, WarningCode};

/// The style of a child with the classes `child` below `parent`.
fn below(parent: &str, child: &str, direction: Direction) -> ComputedStyle {
    let system = app_system();
    let parent = style(&system, parent);
    system.class_list(child).compute_child(
        parent.between.as_deref(),
        &NodeContext::new(0, 2, direction),
        &[],
    )
}

fn points(value: Option<LengthOrAuto>) -> Option<f32> {
    match value {
        Some(LengthOrAuto::Length(length)) => Some(length.pt),
        Some(LengthOrAuto::Auto) => Some(f32::NAN),
        None => None,
    }
}

/// Margins in points: top, right, bottom, left.
fn margins(parent: &str, child: &str) -> [Option<f32>; 4] {
    let Edges {
        top,
        right,
        bottom,
        left,
    } = below(parent, child, Direction::Ltr).margin;
    [top, right, bottom, left].map(points)
}

/// Border widths in points: top, right, bottom, left.
fn borders(parent: &str, child: &str) -> [Option<f32>; 4] {
    let Edges {
        top,
        right,
        bottom,
        left,
    } = below(parent, child, Direction::Ltr).border_width;
    [top, right, bottom, left].map(|width| width.map(|width| width.pt))
}

#[test]
fn space_sets_the_margins_between_children() {
    let y = |start, end| [Some(start), None, Some(end), None];
    let x = |start, end| [None, Some(end), None, Some(start)];
    for (classes, expected) in [
        ("space-y-4", y(0.0, 12.0)),
        ("space-y-0.5", y(0.0, 1.5)),
        ("space-y-px", y(0.0, 0.75)),
        ("space-y-[7pt]", y(0.0, 7.0)),
        ("space-y-[calc(1pt+2pt)]", y(0.0, 3.0)),
        ("-space-y-2", y(0.0, -6.0)),
        ("space-y-2 space-y-4", y(0.0, 12.0)),
        ("space-y-4 space-y-reverse", y(12.0, 0.0)),
        ("space-y-reverse space-y-4", y(12.0, 0.0)),
        ("space-y-4! space-y-reverse", y(0.0, 12.0)),
        ("space-y-4! space-y-reverse!", y(12.0, 0.0)),
        ("space-y-4 space-y-reverse!", y(12.0, 0.0)),
        ("space-x-4", x(0.0, 12.0)),
        ("-space-x-4 space-x-reverse", x(-12.0, 0.0)),
        ("space-x-4 space-y-reverse", x(0.0, 12.0)),
        ("print:space-x-2 space-x-4", x(0.0, 6.0)),
        ("space-y-reverse", [None; 4]),
    ] {
        assert_eq!(margins(classes, ""), expected, "{classes}");
    }
    assert_eq!(
        margins("space-x-1 space-y-2", ""),
        [Some(0.0), Some(3.0), Some(6.0), Some(0.0)]
    );
}

#[test]
fn divide_sets_the_borders_between_children() {
    let y = |start, end| [Some(start), None, Some(end), None];
    for (classes, expected) in [
        ("divide-y", y(0.0, 0.75)),
        ("divide-y-2", y(0.0, 1.5)),
        ("divide-y-0", y(0.0, 0.0)),
        ("divide-y-[3pt]", y(0.0, 3.0)),
        ("divide-y-4 divide-y-reverse", y(3.0, 0.0)),
        ("divide-x", [None, Some(0.75), None, Some(0.0)]),
        ("divide-dashed divide-red-500", [None; 4]),
    ] {
        assert_eq!(borders(classes, ""), expected, "{classes}");
    }
    let child = below("divide-y divide-dashed divide-brand", "", Direction::Ltr);
    assert_eq!(child.border_style, Some(BorderStyle::Dashed));
    let Edges {
        top,
        right,
        bottom,
        left,
    } = child.border_color;
    for color in [top, right, bottom, left] {
        assert_eq!(hex(color), "#0f766e");
    }
    let faded = below("divide-[#112233]/50", "", Direction::Ltr);
    assert_eq!(hex(faded.border_color.top), "#11223380");
}

#[test]
fn logical_sides_follow_the_direction_of_the_child() {
    let child = below("space-x-4 divide-x", "", Direction::Rtl);
    assert_eq!(points(child.margin.left), Some(12.0));
    assert_eq!(points(child.margin.right), Some(0.0));
    assert_eq!(child.border_width.left, Some(Length::pt(0.75)));
    assert_eq!(child.border_width.right, Some(Length::ZERO));
}

#[test]
fn a_class_of_the_child_wins() {
    for (parent, child, expected) in [
        ("space-y-4", "mb-1", [Some(0.0), None, Some(3.0), None]),
        ("space-y-4", "mt-1", [Some(3.0), None, Some(12.0), None]),
        ("space-y-4", "m-1", [Some(3.0); 4]),
        ("space-y-4!", "mb-1", [Some(0.0), None, Some(12.0), None]),
        ("space-y-4!", "mt-1", [Some(0.0), None, Some(12.0), None]),
        ("space-y-4!", "mb-1!", [Some(0.0), None, Some(3.0), None]),
        (
            "space-y-4! space-y-8",
            "mb-1",
            [Some(0.0), None, Some(12.0), None],
        ),
    ] {
        assert_eq!(margins(parent, child), expected, "{parent} > {child}");
    }
    assert_eq!(borders("divide-y-2", "border"), [Some(0.75); 4]);
    let child = below("divide-y divide-red-500", "border-t-brand", Direction::Ltr);
    assert_eq!(hex(child.border_color.top), "#0f766e");
    assert_ne!(hex(child.border_color.bottom), "#0f766e");
}

#[test]
fn values_tailwind_rejects_are_reported() {
    let system = system();
    for class in [
        "space-y",
        "space-y-auto",
        "space-y-full",
        "space-y-0.3",
        "space-x-1/2",
        "divide",
        "divide-foo",
        "divide-hidden",
        "divide-y-red-500",
        "divide-y-1.5",
        "divide-y-2/50",
        "divide-y-[red]",
        "divide-[2px]",
        "-divide-y-2",
    ] {
        let code = issue(&system, class).code;
        assert!(
            matches!(code, WarningCode::InvalidValue | WarningCode::UnknownClass),
            "{class}: {code:?}"
        );
    }
}

fn styled(content: &str, strict: bool) -> Result<(DocumentStyles, Vec<Warning>), crate::Error> {
    // The channel has the numbers 1 to 3 for data tables.
    let values = [1.0_f64, 2.0, 3.0].map(f64::to_le_bytes).concat();
    let json = format!(
        r#"{{"v":1,"channel":{{"text":0,"ends":1,"values":2}},"pages":[{{"children":[{content}]}}]}}"#
    );
    let channel = vec![Vec::new(), Vec::new(), values];
    let document = decode(json.as_bytes(), &channel, &Limits::default())?;
    style_document(&document, &system(), strict)
}

/// Per node of a page in pre-order, the points of its bottom margin and of
/// its bottom and right border.
fn sides(content: &str) -> Vec<[f32; 3]> {
    let (styles, warnings) = styled(content, true).expect("styles");
    assert!(warnings.is_empty(), "{warnings:?}");
    let node = |id| {
        let style = styles.pools.computed(id);
        [
            points(style.margin.bottom).unwrap_or(0.0),
            style.border_width.bottom.map_or(0.0, |width| width.pt),
            style.border_width.right.map_or(0.0, |width| width.pt),
        ]
    };
    styles.pages[0]
        .nodes
        .iter()
        .map(|style| node(style.computed))
        .collect()
}

const NONE: [f32; 3] = [0.0; 3];

#[test]
fn every_child_but_the_last_is_styled() {
    let text = r#"{"t":"text","text":"a"}"#;
    let content = format!(
        r#"{{"t":"view","className":"space-y-4 divide-y","children":[
            {text},
            {{"t":"view","children":[{text},{text}]}},
            {{"t":"text","text":"a","style":{{"marginBottom":5}}}},
            {{"t":"text","text":"a","className":"hidden"}},
            {text}
        ]}}"#
    );
    let between = [12.0, 0.75, 0.0];
    assert_eq!(
        sides(&content),
        [
            NONE,
            between,
            between,
            // The grandchildren take nothing.
            NONE,
            NONE,
            [5.0, 0.75, 0.0],
            between,
            NONE,
        ]
    );
    let only = format!(r#"{{"t":"view","className":"space-y-4 divide-y","children":[{text}]}}"#);
    assert_eq!(sides(&only), [NONE, NONE]);
}

#[test]
fn children_with_equal_classes_share_their_style() {
    let text = r#"{"t":"text","text":"a","className":"odd:p-1"}"#;
    let list = [text; 50].join(",");
    let content = format!(r#"{{"t":"view","className":"space-y-4","children":[{list}]}}"#);
    let (styles, _) = styled(&content, true).expect("styles");
    let nodes = &styles.pages[0].nodes[1..];
    assert_eq!(nodes[0].computed, nodes[48].computed);
    assert_eq!(nodes[1].computed, nodes[47].computed);
    assert_ne!(nodes[0].computed, nodes[1].computed);
    assert_ne!(nodes[1].computed, nodes[49].computed);
}

#[test]
fn a_table_divides_its_rows_and_a_row_its_cells() {
    let cell = r#"{"t":"cell","children":[]}"#;
    let row = |extra: &str| format!(r#"{{"t":"row"{extra},"children":[{cell},{cell}]}}"#);
    let line = [0.0, 0.75, 0.0];
    let cells = [NONE, NONE];
    // Header rows are shown first and footer rows last.
    let content = format!(
        r#"{{"t":"table","className":"divide-y","children":[{},{},{}]}}"#,
        row(r#","footer":true"#),
        row(""),
        row(r#","header":true"#)
    );
    let expected: Vec<_> = [NONE, NONE]
        .into_iter()
        .chain(cells)
        .chain([line])
        .chain(cells)
        .chain([line])
        .chain(cells)
        .collect();
    assert_eq!(sides(&content), expected);
    let content = format!(
        r#"{{"t":"table","children":[{}]}}"#,
        row(r#","className":"divide-x""#)
    );
    assert_eq!(sides(&content), [NONE, NONE, [0.0, 0.0, 0.75], NONE]);
}

#[test]
fn a_data_table_divides_its_generated_rows() {
    // The rows, whose cells have one more style for their text each.
    let lines = |json: &str| -> Vec<bool> {
        let (styles, warnings) = styled(json, true).expect("styles");
        assert!(warnings.is_empty(), "{warnings:?}");
        let table = styles.pages[0].nodes[0].table.expect("a table");
        let rows = styles.pages[0].nodes[1..]
            .chunks(3)
            .chain(styles.pools.table(table).body_style_variants());
        rows.map(|row| {
            let style = styles.pools.computed(row[0].computed);
            style
                .border_width
                .bottom
                .is_some_and(|width| width.pt > 0.0)
        })
        .collect()
    };
    let table = |sum: bool, extra: &str| {
        format!(
            r#"{{"t":"table","className":"divide-y","rows":3,"columns":[{{"header":"a","values":{{"at":0,"len":3}},"sum":{sum}}}]{extra}}}"#
        )
    };
    // The header, then the first, middle and last body row.
    assert_eq!(lines(&table(false, "")), [true, true, true, false]);
    // The totals row is the last one, and the running totals stand before it.
    let totals = r#","totals":{"label":"b"},"runningTotals":{"carryForwardLabel":"c","broughtForwardLabel":"d"}"#;
    assert_eq!(
        lines(&table(true, totals)),
        [true, false, true, true, true, true, true]
    );
}

#[test]
fn classes_without_an_effect_are_reported() {
    let text = r#"{"t":"text","text":"a"}"#;
    let cell = r#"{"t":"cell","children":[]}"#;
    let spans = r#"[{"t":"span","text":"a"},{"t":"span","text":"b"}]"#;
    for (content, expected) in [
        (
            format!(r#"{{"t":"text","className":"space-x-2","text":{spans}}}"#),
            Some((WarningCode::UnsupportedClass, "inline text")),
        ),
        (
            r#"{"t":"text","className":"divide-x","text":"a"}"#.to_owned(),
            Some((WarningCode::NoEffect, "no children")),
        ),
        (
            format!(
                r#"{{"t":"table","className":"space-y-2","children":[{{"t":"row","children":[{cell}]}}]}}"#
            ),
            Some((WarningCode::NoEffect, "use `gap-*`")),
        ),
        (
            format!(
                r#"{{"t":"table","children":[{{"t":"row","className":"space-x-2","children":[{cell}]}}]}}"#
            ),
            Some((WarningCode::NoEffect, "use `gap-*`")),
        ),
        (
            format!(r#"{{"t":"view","className":"space-x-2 divide-x","children":[{text}]}}"#),
            None,
        ),
    ] {
        let (_, warnings) = styled(&content, false).expect("styles");
        let reported: Vec<_> = warnings.iter().map(Warning::code).collect();
        assert_eq!(
            reported,
            expected
                .map(|(code, _)| code)
                .into_iter()
                .collect::<Vec<_>>(),
            "{content}"
        );
        if let Some((code, message)) = expected {
            assert!(warnings[0].message().contains(message), "{warnings:?}");
            let fails = styled(&content, true).is_err();
            assert_eq!(fails, code == WarningCode::UnsupportedClass, "{content}");
        }
    }
}

#[test]
fn the_parent_decides_with_its_own_variants() {
    let system = system();
    let list = system.class_list("first:space-y-4 rtl:divide-x");
    assert!(list.issues().is_empty());
    assert!(list.compute(&row(0, 2), &[]).between.is_some());
    assert!(list.compute(&row(1, 2), &[]).between.is_none());
}
