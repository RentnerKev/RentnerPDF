//! Hostile SVGs (07 – Security, Phase 7 review): the inputs that crashed,
//! hung or exhausted memory in usvg, svgtypes and kurbo. With the own
//! converter each of them renders bounded or fails fast with an engine
//! error at the node's path; none may panic, recurse deeply or grow
//! without bound.

use rentnerpdf::{ErrorCode, RenderInput, WarningCode};

use super::{document, render_svg};
use crate::common::{engine, streams};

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

/// Renders and returns the PDF and the codes of its warnings.
fn render_bounded(body: &str) -> (Vec<u8>, Vec<WarningCode>) {
    let json = document(r#"{"t":"text","text":"x"},{"t":"svg","asset":0}"#);
    let output = engine()
        .render_detailed(
            RenderInput::new(json.as_bytes()).with_assets(vec![svg(body).into_bytes()]),
        )
        .unwrap_or_else(|error| panic!("{error}: {}", body.get(..200).unwrap_or(body)));
    let codes = output
        .warnings
        .iter()
        .map(rentnerpdf::Warning::code)
        .collect();
    (output.pdf, codes)
}

/// Path construction operators in all content streams.
fn count_operator(pdf: &[u8], operator: &str) -> usize {
    streams(pdf)
        .iter()
        .flat_map(|stream| stream.split_whitespace())
        .filter(|token| *token == operator)
        .count()
}

#[test]
fn arcs_split_into_at_most_four_curves() {
    // kurbo split an arc by the sixth root of its radius: radii scaled to
    // reach 1e60 took about 10^10 segments. The own split needs no more
    // than four cubic curves per arc, whatever the radii; coordinates
    // beyond `f32` drop the path.
    render_bounded(r#"<path d="M0 0 A1 1 0 1 0 1e60 0" fill="black"/>"#);
    let arcs = "A1 1 0 1 0 1e28 0 A1 1 0 1 0 0 0 ".repeat(200);
    let (pdf, _) = render_bounded(&format!(r#"<path d="M0 0 {arcs}" stroke="black"/>"#));
    assert!(count_operator(&pdf, "c") <= 400 * 4);
    let (pdf, _) = render_bounded(r#"<path d="M10 10 A40 40 0 1 0 90 90" stroke="black"/>"#);
    let curves = count_operator(&pdf, "c");
    assert!((1..=4).contains(&curves), "{curves} curves");
}

#[test]
fn runs_of_commands_that_draw_nothing_stay_flat() {
    // svgtypes recursed once per `Z` after a `Z`; 1,000 overflowed a 2 MiB
    // stack. The own parser is a loop and adds one close per run.
    let path = |closes: usize| {
        let (pdf, _) = render_bounded(&format!(
            r#"<path d="M0 0 L10 10 L0 10{}" fill="black"/>"#,
            "Z".repeat(closes)
        ));
        count_operator(&pdf, "h")
    };
    assert_eq!(path(100_000), path(1));
    render_bounded(r#"<path d="M0 0 L10 10 ZZ M20 20 L30 30 Z"/>"#);
}

#[test]
fn reference_cycles_are_refused() {
    let cases = [
        r##"<defs><clipPath id="a"><rect width="5" height="5" clip-path="url(#b)"/></clipPath><clipPath id="b"><rect width="5" height="5" clip-path="url(#c)"/></clipPath><clipPath id="c"><rect width="5" height="5" clip-path="url(#a)"/></clipPath></defs><rect width="5" height="5" clip-path="url(#a)"/>"##,
        // A clip path clipped by itself, set by CSS.
        r##"<style>.c { clip-path: url(#c) }</style><defs><clipPath id="c" class="c"><rect width="5" height="5"/></clipPath></defs><rect width="5" height="5" clip-path="url(#c)"/>"##,
        // A gradient `href` chain that loops away from its start: usvg
        // followed it forever.
        r##"<defs><linearGradient id="g0" href="#g1"/><linearGradient id="g1" href="#g2"/><linearGradient id="g2" href="#g1"/></defs><rect width="5" height="5" fill="url(#g0)"/>"##,
        r##"<defs><g id="a"><use href="#b"/></g><g id="b"><use href="#c"/></g><g id="c"><use href="#a"/></g></defs><use href="#a"/>"##,
        // A `<use>` inside the element it copies.
        r##"<g id="self"><rect width="5" height="5"/><use href="#self"/></g>"##,
    ];
    for body in cases {
        assert_refused(body, ErrorCode::UnsupportedImage, "reference cycle");
    }
    render_bounded(
        r##"<defs><clipPath id="c"><rect width="50" height="50"/></clipPath><linearGradient id="g"><stop offset="0"/><stop offset="1" stop-color="red"/></linearGradient><linearGradient id="h" href="#g"/></defs><rect width="80" height="80" fill="url(#h)" clip-path="url(#c)"/>"##,
    );
}

#[test]
fn cycles_through_unsupported_features_render_without_them() {
    // Masks and patterns are not drawn, so cycles through them are never
    // followed: usvg detected cycles of one or two masks only, and three
    // recursed until the stack overflowed.
    let unsupported = [WarningCode::UnsupportedSvgFeature];
    let cases: [(&str, &[WarningCode]); 3] = [
        (
            r##"<defs><mask id="a"><rect width="5" height="5" mask="url(#b)"/></mask><mask id="b"><rect width="5" height="5" mask="url(#c)"/></mask><mask id="c"><rect width="5" height="5" mask="url(#a)"/></mask></defs><rect width="5" height="5" mask="url(#a)"/>"##,
            &unsupported,
        ),
        // A mask on a clip path's child does not apply (only its geometry
        // clips), so the mask's clip path is never reached.
        (
            r##"<style>.m { mask: url(#m) }</style><defs><mask id="m"><rect width="5" height="5" clip-path="url(#c)"/></mask><clipPath id="c"><rect class="m" width="5" height="5"/></clipPath></defs><rect width="5" height="5" style="clip-path: url(#c)"/>"##,
            &[],
        ),
        (
            r##"<g fill="url(#p)"><defs><pattern id="p" width="4" height="4"><rect width="2" height="2"/></pattern></defs><rect width="5" height="5"/></g>"##,
            &unsupported,
        ),
    ];
    for (body, expected) in cases {
        let (_, warnings) = render_bounded(body);
        assert_eq!(warnings, expected, "{body}");
    }
}

#[test]
fn markers_inside_markers_are_not_expanded() {
    // usvg copied every marker onto every vertex, also inside other
    // markers: four levels of 50 vertices were 6.25 million copies from
    // 1 KiB. Markers are not drawn.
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
    let (pdf, warnings) = render_bounded(&format!("<defs>{defs}</defs>{}", path("m3")));
    assert_eq!(warnings, [WarningCode::UnsupportedSvgFeature]);
    assert_eq!(count_operator(&pdf, "re"), 0, "no marker content");
}

#[test]
fn referenced_content_counts_per_reference() {
    // Patterns and filters are not drawn, so their content is not copied.
    let pattern: String = (0..1_000)
        .map(|i| format!(r#"<rect x="{i}" width="1" height="1"/>"#))
        .collect();
    let users = r#"<rect width="5" height="5" fill="url(#p)"/>"#.repeat(300);
    render_bounded(&format!(
        r#"<defs><pattern id="p" width="10" height="10">{pattern}</pattern></defs>{users}"#
    ));
    render_bounded(&r#"<rect width="5" height="5" filter="blur(2px)"/>"#.repeat(1_000));
    // A gradient's stops are written again for every element it paints:
    // 1,000 stops count 32 elements per reference.
    let stops: String = (0..1_000)
        .map(|i| format!(r#"<stop offset="{}"/>"#, f64::from(i) / 1000.0))
        .collect();
    let users = r#"<rect width="5" height="5" fill="url(#g)"/>"#.repeat(7_000);
    assert_refused(
        &format!(r#"<defs><linearGradient id="g">{stops}</linearGradient></defs>{users}"#),
        ErrorCode::LimitExceeded,
        "elements",
    );
}

#[test]
fn huge_radii_stay_four_curves() {
    // kurbo split circles by the sixth root of their radius: one of radius
    // 1e30 was about 150,000 curve segments.
    let (pdf, _) = render_bounded(&r#"<circle r="1e30" fill="black"/>"#.repeat(60));
    assert!(count_operator(&pdf, "c") <= 60 * 4);
    // Relative font sizes compound, and `em` radii follow them.
    let nested = format!(
        r#"{}{}{}"#,
        r#"<g font-size="1000%">"#.repeat(30),
        r#"<circle r="1em"/>"#.repeat(60),
        "</g>".repeat(30)
    );
    render_bounded(&nested);
}

#[test]
fn deep_nesting_is_refused() {
    // usvg allowed 1,024 levels, which overflowed the 1 MiB stack of
    // WebAssembly; the converter keeps its own stack and allows 256.
    let nest = |depth: usize| {
        format!(
            r#"{}<rect width="5" height="5"/>{}"#,
            r#"<g opacity="0.9">"#.repeat(depth),
            "</g>".repeat(depth)
        )
    };
    assert_refused(&nest(300), ErrorCode::LimitExceeded, "256 levels");
    render_bounded(&nest(200));
    // `<use>` copies count as levels too.
    let mut chain = String::from(r#"<defs><rect id="l0" width="5" height="5"/>"#);
    for level in 1..200 {
        chain.push_str(&format!(
            r##"<g id="l{level}"><use href="#l{}"/></g>"##,
            level - 1
        ));
    }
    chain.push_str(r##"</defs><use href="#l199"/>"##);
    assert_refused(&chain, ErrorCode::LimitExceeded, "256 levels");
    // Clip paths clipped by clip paths nest at most 16 levels.
    let mut clips =
        String::from(r#"<defs><clipPath id="c0"><rect width="5" height="5"/></clipPath>"#);
    for level in 1..20 {
        clips.push_str(&format!(
            r#"<clipPath id="c{level}" clip-path="url(#c{})"><rect width="5" height="5"/></clipPath>"#,
            level - 1
        ));
    }
    clips.push_str(r#"</defs><rect width="5" height="5" clip-path="url(#c19)"/>"#);
    assert_refused(&clips, ErrorCode::LimitExceeded, "16 levels");
}

#[test]
fn the_deepest_svg_renders_on_a_small_stack() {
    // WebAssembly runs with 1 MiB of stack: the deepest SVG the limits
    // allow, with clip masks and groups at every level, must fit.
    let depth = 250;
    let body = format!(
        r#"<defs><clipPath id="c"><rect width="50" height="50"/><circle r="5" cx="60" cy="60"/></clipPath></defs>{}<text x="1" y="9">deep</text>{}"#,
        r#"<g opacity="0.95" clip-path="url(#c)">"#.repeat(depth),
        "</g>".repeat(depth)
    );
    let markup = svg(&body);
    std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(move || render_svg(&markup).map(|_| ()))
        .expect("thread")
        .join()
        .expect("no stack overflow")
        .expect("render");
}

#[test]
fn selectors_match_in_linear_time() {
    // simplecss tried every chain of ancestors per descendant combinator:
    // eight of them over 200 nested groups were C(200, 8) ≈ 5.5 × 10^13
    // steps. The own matcher keeps prefix states per element.
    let (pdf, _) = render_bounded(&format!(
        r#"<style>x g g g g g g g g {{ fill: red }} g > g > rect {{ fill: blue }}</style>{}<rect width="5" height="5"/>{}"#,
        "<g>".repeat(200),
        "</g>".repeat(200)
    ));
    let content = streams(&pdf).join("\n");
    assert!(content.contains("0 0 1 rg"), "the child selector matches");
    // Every rule counts as an element before the sheet is parsed.
    let rules = format!(
        r#"<style>{}</style><rect width="5" height="5"/>"#,
        "a{fill:red}".repeat(200_001)
    );
    assert_refused(&rules, ErrorCode::LimitExceeded, "elements");
}
