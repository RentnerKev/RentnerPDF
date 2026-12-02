//! Hostile SVGs (07 – Security, Phase 7 review): what usvg would expand,
//! split or recurse into is measured before it converts anything, so each
//! of these fails fast with an engine error instead of exhausting memory,
//! CPU or the stack. Each case was a crash, hang or memory blow-up before.

use rentnerpdf::ErrorCode;

use super::render_svg;

fn svg(body: &str) -> String {
    format!(r#"<svg xmlns="http://www.w3.org/2000/svg" width="100" height="100">{body}</svg>"#)
}

fn assert_refused(body: &str, code: ErrorCode, message: &str) {
    let Err(error) = render_svg(&svg(body)) else {
        panic!("rendered: {}", body.get(..200).unwrap_or(body));
    };
    assert_eq!(error.code(), code, "{error}");
    assert!(error.to_string().contains(message), "{error}");
    assert_eq!(error.path(), Some("pages[0].children[1]"), "{error}");
}

#[test]
fn arcs_that_split_into_endless_segments_are_refused() {
    // kurbo splits an arc by the sixth root of its radius: radii scaled to
    // reach 1e60 would take about 10^10 segments.
    assert_refused(
        r#"<path d="M0 0 A1 1 0 1 0 1e60 0"/>"#,
        ErrorCode::LimitExceeded,
        "65536 curve segments",
    );
    // Many large but finite arcs exhaust the element budget instead.
    let arcs = "A1 1 0 1 0 1e28 0 A1 1 0 1 0 0 0 ".repeat(200);
    assert_refused(
        &format!(r#"<path d="M0 0 {arcs}"/>"#),
        ErrorCode::LimitExceeded,
        "elements",
    );
    render_svg(&svg(
        r#"<path d="M10 10 A40 40 0 1 0 90 90 a5 5 0 0 1 5 5"/>"#,
    ))
    .expect("ordinary arcs render");
}

#[test]
fn runs_of_commands_that_draw_nothing_are_refused() {
    // svgtypes recurses once per `Z` after a `Z`; 1,000 overflowed a 2 MiB
    // stack.
    assert_refused(
        &format!(r#"<path d="M0 0 L10 10{}"/>"#, "Z".repeat(1_000)),
        ErrorCode::LimitExceeded,
        "draw nothing",
    );
    render_svg(&svg(r#"<path d="M0 0 L10 10 ZZ M20 20 L30 30 Z"/>"#)).expect("a few render");
}

#[test]
fn reference_cycles_are_refused() {
    let cases = [
        // usvg detects cycles of one or two masks only; three recursed
        // until the stack overflowed.
        r##"<defs><mask id="a"><rect width="5" height="5" mask="url(#b)"/></mask><mask id="b"><rect width="5" height="5" mask="url(#c)"/></mask><mask id="c"><rect width="5" height="5" mask="url(#a)"/></mask></defs><rect width="5" height="5" mask="url(#a)"/>"##,
        r##"<defs><clipPath id="a"><rect width="5" height="5" clip-path="url(#b)"/></clipPath><clipPath id="b"><rect width="5" height="5" clip-path="url(#c)"/></clipPath><clipPath id="c"><rect width="5" height="5" clip-path="url(#a)"/></clipPath></defs><rect width="5" height="5" clip-path="url(#a)"/>"##,
        // Mixed kinds, and references set by CSS.
        r##"<style>.m { mask: url(#m) }</style><defs><mask id="m"><rect width="5" height="5" clip-path="url(#c)"/></mask><clipPath id="c"><rect class="m" width="5" height="5"/></clipPath></defs><rect width="5" height="5" style="clip-path: url(#c)"/>"##,
        // A pattern painting its own content through an inherited fill.
        r##"<g fill="url(#p)"><defs><pattern id="p" width="4" height="4"><rect width="2" height="2"/></pattern></defs><rect width="5" height="5"/></g>"##,
        // A gradient `href` chain that loops away from its start: usvg
        // followed it forever.
        r##"<defs><linearGradient id="g0" href="#g1"/><linearGradient id="g1" href="#g2"/><linearGradient id="g2" href="#g1"/></defs><rect width="5" height="5" fill="url(#g0)"/>"##,
        r##"<defs><g id="a"><use href="#b"/></g><g id="b"><use href="#c"/></g><g id="c"><use href="#a"/></g></defs><use href="#a"/>"##,
    ];
    for body in cases {
        assert_refused(body, ErrorCode::UnsupportedImage, "reference cycle");
    }
    render_svg(&svg(
        r##"<defs><clipPath id="c"><rect width="50" height="50"/></clipPath><linearGradient id="g"><stop offset="0"/><stop offset="1" stop-color="red"/></linearGradient><linearGradient id="h" href="#g"/></defs><rect width="80" height="80" fill="url(#h)" clip-path="url(#c)"/>"##,
    ))
    .expect("references without cycles render");
}

#[test]
fn markers_inside_markers_count_per_vertex() {
    // Every marker is copied onto every vertex, also inside other markers:
    // four levels of 50 vertices are 6.25 million copies from 1 KiB.
    let vertices: String = (0..50).map(|i| format!(" L{i} {}", i % 7)).collect();
    let path = |marker: &str| {
        format!(r#"<path d="M0 0{vertices}" marker-mid="url(#{marker})" stroke="black"/>"#)
    };
    let mut defs = String::from(r#"<marker id="m0"><rect width="1" height="1"/></marker>"#);
    for level in 1..4 {
        defs.push_str(&format!(
            r#"<marker id="m{level}">{}</marker>"#,
            path(&format!("m{}", level - 1))
        ));
    }
    assert_refused(
        &format!("<defs>{defs}</defs>{}", path("m3")),
        ErrorCode::LimitExceeded,
        "elements",
    );
    render_svg(&svg(&format!(
        r#"<defs><marker id="arrow" markerWidth="4" markerHeight="4"><path d="M0 0 L4 2 L0 4 Z"/></marker></defs>{}"#,
        path("arrow")
    )))
    .expect("arrowheads render");
}

#[test]
fn referenced_content_counts_per_reference() {
    // Patterns (and masks and filters in `objectBoundingBox` units) are
    // converted again for every element that uses them.
    let pattern: String = (0..1_000)
        .map(|i| format!(r#"<rect x="{i}" width="1" height="1"/>"#))
        .collect();
    let users = r#"<rect width="5" height="5" fill="url(#p)"/>"#.repeat(300);
    assert_refused(
        &format!(
            r#"<defs><pattern id="p" width="10" height="10">{pattern}</pattern></defs>{users}"#
        ),
        ErrorCode::LimitExceeded,
        "elements",
    );
    // Every filtered element is rasterized.
    let filtered = r#"<rect width="5" height="5" filter="blur(2px)"/>"#.repeat(1_000);
    assert_refused(&filtered, ErrorCode::LimitExceeded, "elements");
}

#[test]
fn huge_radii_count_their_curve_segments() {
    // A circle's segments grow with the sixth root of its radius: one of
    // radius 1e30 is about 150,000 curve segments.
    let circles = r#"<circle r="1e30" fill="black"/>"#.repeat(60);
    assert_refused(&circles, ErrorCode::LimitExceeded, "elements");
    // Relative font sizes compound, and `em` radii follow them.
    let nested = format!(
        r#"{}{}{}"#,
        r#"<g font-size="1000%">"#.repeat(30),
        r#"<circle r="1em"/>"#.repeat(60),
        "</g>".repeat(30)
    );
    assert_refused(&nested, ErrorCode::LimitExceeded, "elements");
}

#[test]
fn deep_nesting_is_refused() {
    // usvg allows 1,024 levels, which overflowed the 1 MiB stack of
    // WebAssembly; the expansion allows 256.
    let nest = |depth: usize| {
        format!(
            r#"{}<rect width="5" height="5"/>{}"#,
            r#"<g opacity="0.9">"#.repeat(depth),
            "</g>".repeat(depth)
        )
    };
    assert_refused(&nest(300), ErrorCode::LimitExceeded, "256 levels");
    render_svg(&svg(&nest(200))).expect("200 levels render");
    // References count as levels too.
    let mut chain = String::from(r#"<defs><mask id="m0"><rect width="5" height="5"/></mask>"#);
    for level in 1..300 {
        chain.push_str(&format!(
            r#"<mask id="m{level}"><rect width="5" height="5" mask="url(#m{})"/></mask>"#,
            level - 1
        ));
    }
    chain.push_str(r#"</defs><rect width="5" height="5" mask="url(#m299)"/>"#);
    assert_refused(&chain, ErrorCode::LimitExceeded, "256 levels");
}

#[test]
fn selectors_that_backtrack_endlessly_are_refused() {
    // simplecss tries every chain of ancestors per descendant combinator:
    // eight of them over 200 nested groups are C(200, 8) ≈ 5.5 × 10^13 steps.
    let body = format!(
        r#"<style>x g g g g g g g g {{ fill: red }}</style>{}<rect width="5" height="5"/>{}"#,
        "<g>".repeat(200),
        "</g>".repeat(200)
    );
    assert_refused(&body, ErrorCode::LimitExceeded, "selectors");
    // Each rule costs simplecss and usvg about 150 bytes; rules count as
    // elements before the sheet is parsed.
    let rules = format!(
        r#"<style>{}</style><rect width="5" height="5"/>"#,
        "a{fill:red}".repeat(200_001)
    );
    assert_refused(&rules, ErrorCode::LimitExceeded, "elements");
}
