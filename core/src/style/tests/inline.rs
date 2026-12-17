//! Typed `style` properties mean the same as the Tailwind CSS classes for them.

use super::system;
use crate::ir::{Document, Node, Style};
use crate::style::decl::Decl;
use crate::style::inline::declarations;

/// The typed style of a node with the JSON object `style`.
fn typed(style: &str) -> Style {
    let json = format!(r#"{{"v":1,"pages":[{{"children":[{{"t":"view","style":{style}}}]}}]}}"#);
    let document = Document::from_json(json.as_bytes()).expect("a document");
    let Some(Node::View(view)) = document.pages[0].children.first() else {
        panic!("a view");
    };
    view.style.as_deref().expect("a style").clone()
}

#[track_caller]
fn assert_same(style: &str, classes: &str) {
    let system = system();
    let (decls, issues) = declarations(&typed(style), system.theme());
    assert!(issues.is_empty(), "{style}: {issues:?}");
    let list = system.class_list(classes);
    assert!(list.issues().is_empty(), "{classes}: {:?}", list.issues());
    // A font size class also takes the line height of a theme size, which a length has not.
    let is_pair = |decl: &&Decl| matches!(decl, Decl::FontSizePairs(_));
    let expected: Vec<_> = list
        .decls()
        .filter(|decl| !is_pair(decl))
        .cloned()
        .collect();
    assert_eq!(decls, expected, "{style}");
}

/// Keywords of a property with the class for each of them.
#[track_caller]
fn assert_keywords(property: &str, keywords: &[(&str, &str)]) {
    for (keyword, class) in keywords {
        assert_same(&format!(r#"{{"{property}":"{keyword}"}}"#), class);
    }
}

#[test]
fn keywords_of_boxes_match_their_classes() {
    let display = [
        ("block", "block"),
        ("inline", "inline"),
        ("inline-block", "inline-block"),
        ("flex", "flex"),
        ("inline-flex", "inline-flex"),
        ("grid", "grid"),
        ("inline-grid", "inline-grid"),
        ("none", "hidden"),
    ];
    assert_keywords("display", &display);
    let directions = [
        ("row", "flex-row"),
        ("row-reverse", "flex-row-reverse"),
        ("column", "flex-col"),
        ("column-reverse", "flex-col-reverse"),
    ];
    assert_keywords("flexDirection", &directions);
    let wraps = [
        ("nowrap", "flex-nowrap"),
        ("wrap", "flex-wrap"),
        ("wrap-reverse", "flex-wrap-reverse"),
    ];
    assert_keywords("flexWrap", &wraps);
    let items = [
        ("start", "items-start"),
        ("flex-start", "items-start"),
        ("end", "items-end"),
        ("flex-end", "items-end"),
        ("center", "items-center"),
        ("baseline", "items-baseline"),
        ("stretch", "items-stretch"),
    ];
    assert_keywords("alignItems", &items);
    let own = items.map(|(keyword, class)| (keyword, class.replace("items", "self")));
    for (keyword, class) in &own {
        assert_keywords("alignSelf", &[(keyword, class)]);
    }
    assert_keywords("alignSelf", &[("auto", "self-auto")]);
    let justify = [
        ("normal", "justify-normal"),
        ("start", "justify-start"),
        ("flex-start", "justify-start"),
        ("end", "justify-end"),
        ("flex-end", "justify-end"),
        ("center", "justify-center"),
        ("space-between", "justify-between"),
        ("space-around", "justify-around"),
        ("space-evenly", "justify-evenly"),
        ("stretch", "justify-stretch"),
    ];
    assert_keywords("justifyContent", &justify);
    let borders = ["solid", "dashed", "dotted", "double", "hidden", "none"];
    for border in borders {
        assert_keywords("borderStyle", &[(border, &format!("border-{border}"))]);
    }
}

#[test]
fn keywords_of_text_match_their_classes() {
    assert_keywords(
        "fontStyle",
        &[("normal", "not-italic"), ("italic", "italic")],
    );
    let decorations = [
        ("none", "no-underline"),
        ("underline", "underline"),
        ("overline", "overline"),
        ("line-through", "line-through"),
    ];
    assert_keywords("textDecoration", &decorations);
    let transforms = [
        ("none", "normal-case"),
        ("uppercase", "uppercase"),
        ("lowercase", "lowercase"),
        ("capitalize", "capitalize"),
    ];
    assert_keywords("textTransform", &transforms);
    for space in [
        "normal",
        "nowrap",
        "pre",
        "pre-line",
        "pre-wrap",
        "break-spaces",
    ] {
        assert_keywords("whiteSpace", &[(space, &format!("whitespace-{space}"))]);
    }
    for hyphens in ["none", "manual", "auto"] {
        assert_keywords("hyphens", &[(hyphens, &format!("hyphens-{hyphens}"))]);
    }
    for align in ["left", "center", "right", "justify", "start", "end"] {
        assert_keywords("textAlign", &[(align, &format!("text-{align}"))]);
    }
    for align in [
        "baseline",
        "top",
        "middle",
        "bottom",
        "text-top",
        "text-bottom",
        "sub",
        "super",
    ] {
        assert_keywords("verticalAlign", &[(align, &format!("align-{align}"))]);
    }
    for wrap in ["auto", "balance", "pretty"] {
        let style = format!(r#"{{"textWrapStyle":"{wrap}"}}"#);
        let (decls, issues) = declarations(&typed(&style), system().theme());
        assert!(decls.len() == 1 && issues.is_empty(), "{wrap}");
    }
}

#[test]
fn keywords_of_pages_and_images_match_their_classes() {
    for between in [
        "auto",
        "avoid",
        "avoid-page",
        "page",
        "left",
        "right",
        "column",
        "all",
    ] {
        assert_keywords(
            "breakBefore",
            &[(between, &format!("break-before-{between}"))],
        );
        assert_keywords(
            "breakAfter",
            &[(between, &format!("break-after-{between}"))],
        );
    }
    for inside in ["auto", "avoid", "avoid-page", "avoid-column"] {
        assert_keywords(
            "breakInside",
            &[(inside, &format!("break-inside-{inside}"))],
        );
    }
    assert_same(r#"{"widows":3,"orphans":4}"#, "widows-3 orphans-4");
    for fit in ["fill", "contain", "cover", "none", "scale-down"] {
        assert_keywords("objectFit", &[(fit, &format!("object-{fit}"))]);
    }
    for position in [
        "center",
        "top",
        "bottom",
        "left",
        "right",
        "top left",
        "top right",
        "bottom left",
        "bottom right",
    ] {
        let class = format!("object-{}", position.replace(' ', "-"));
        assert_keywords("objectPosition", &[(position, &class)]);
    }
}

#[test]
fn lengths_colors_and_tracks_match_arbitrary_values() {
    for (style, classes) in [
        (
            r#"{"width":"50%","height":"auto","minWidth":12,"maxWidth":"none"}"#,
            "w-[50%] h-auto min-w-[12pt] max-w-none",
        ),
        (
            r#"{"width":"min-content","height":"max-content","minHeight":"fit-content","maxHeight":"2rem"}"#,
            "w-min h-max min-h-fit max-h-[2rem]",
        ),
        (
            r#"{"padding":4,"paddingTop":"1mm","paddingRight":"2mm","paddingBottom":"3mm","paddingLeft":"4mm"}"#,
            "pt-[4pt] pr-[4pt] pb-[4pt] pl-[4pt] pt-[1mm] pr-[2mm] pb-[3mm] pl-[4mm]",
        ),
        (
            r#"{"margin":"auto","marginTop":-2,"marginRight":1,"marginBottom":2,"marginLeft":"auto"}"#,
            "mt-auto mr-auto mb-auto ml-auto mt-[-2pt] mr-[1pt] mb-[2pt] ml-auto",
        ),
        (
            r#"{"flexGrow":2,"flexShrink":0,"flexBasis":"25%"}"#,
            "grow-2 shrink-0 basis-[25%]",
        ),
        (
            r#"{"gap":3,"rowGap":"1cm","columnGap":5}"#,
            "gap-[3pt] gap-y-[1cm] gap-x-[5pt]",
        ),
        (
            r#"{"gridTemplateColumns":"1fr 2fr","gridTemplateRows":"none"}"#,
            "grid-cols-[1fr_2fr] grid-rows-none",
        ),
        (
            r##"{"backgroundColor":"#102030","borderWidth":2,"borderColor":"#ff0000","opacity":0.5}"##,
            "bg-[#102030] border-[2pt] border-[#ff0000] opacity-50",
        ),
        (
            r##"{"color":"#00ff00","fontSize":11,"fontWeight":700,"letterSpacing":"0.1em"}"##,
            "text-[#00ff00] text-[11pt] font-bold tracking-[0.1em]",
        ),
    ] {
        assert_same(style, classes);
    }
}

#[test]
fn values_without_a_meaning_are_ignored_with_their_property() {
    for (property, values) in [
        ("width", [r#""wide""#, r#""none""#, r#""var(--unknown)""#]),
        ("maxWidth", [r#""auto""#, r#""12""#, r#""""#]),
        ("padding", [r#""auto""#, r#""1 2""#, r#""4xx""#]),
        ("margin", [r#""automatic""#, r#""1fr""#, r##""#1""##]),
        ("flexGrow", ["-1", "-0.5", "-100"]),
        ("flexShrink", ["-1", "-0.5", "-100"]),
        ("opacity", ["1.5", "-0.1", "100"]),
        (
            "gridTemplateColumns",
            [r#""1fr wide""#, r#""repeat(0, 1fr)""#, r#""var(--no)""#],
        ),
        ("color", [r#""reddish""#, r##""#12""##, r#""var(--no)""#]),
        (
            "borderColor",
            [r#""reddish""#, r##""#12""##, r#""var(--no)""#],
        ),
        ("fontFamily", [r#""""#, r#"" ""#, r#""var(--no)""#]),
        ("fontSize", ["-1", r#""-2pt""#, r#""big""#]),
        ("fontWeight", ["0", "1001", "5000"]),
        ("lineHeight", ["-1", r#""tall""#, r#""var(--no)""#]),
        ("widows", ["0", "1001", "5000"]),
        ("orphans", ["0", "1001", "5000"]),
    ] {
        for value in values {
            // A valid property next to it stays.
            let style = format!(r#"{{"{property}":{value},"display":"flex"}}"#);
            let (decls, issues) = declarations(&typed(&style), system().theme());
            assert_eq!(decls.len(), 1, "{style}: {decls:?}");
            assert_eq!(issues.len(), 1, "{style}: {issues:?}");
            assert_eq!(issues[0].property, property);
            assert!(!issues[0].message.is_empty());
        }
    }
}
