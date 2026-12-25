//! Tailwind utilities without support, and the advice for each.

/// Real Tailwind utilities without a PDF implementation, by prefix.
pub(crate) struct Unsupported {
    pub(crate) prefix: &'static str,
    /// `true` when the utility has no meaning on paper at all.
    pub(crate) no_effect: bool,
    pub(crate) advice: &'static str,
}

const fn unsupported(prefix: &'static str, advice: &'static str) -> Unsupported {
    Unsupported {
        prefix,
        no_effect: false,
        advice,
    }
}

const fn no_effect(prefix: &'static str) -> Unsupported {
    Unsupported {
        prefix,
        no_effect: true,
        advice: "has no effect on paper",
    }
}

pub(crate) const UNSUPPORTED: &[Unsupported] = &[
    unsupported("space-x-", "use gap-x-* on a flex or grid container"),
    unsupported("space-y-", "use gap-y-* on a flex or grid container"),
    unsupported("divide-", "use border-* on the children"),
    unsupported("shadow", "shadows are not supported yet; use border-*"),
    unsupported(
        "inset-shadow",
        "shadows are not supported yet; use border-*",
    ),
    unsupported("text-shadow", "text shadows are not supported"),
    unsupported("drop-shadow", "filters are not supported"),
    unsupported("ring", "use border-* (rings are box shadows)"),
    unsupported("inset-ring", "use border-* (rings are box shadows)"),
    unsupported("blur", "filters are not supported"),
    unsupported("backdrop-", "filters are not supported"),
    unsupported("rotate-", "transforms are not supported yet"),
    unsupported("scale-", "transforms are not supported yet"),
    unsupported(
        "translate-",
        "transforms are not supported yet; use relative + top/left",
    ),
    unsupported("skew-", "transforms are not supported yet"),
    unsupported("transform", "transforms are not supported yet"),
    unsupported(
        "fixed",
        "use the Page header/footer props for content on every page",
    ),
    unsupported("sticky", "use repeat-header on tables"),
    unsupported("float-", "floats are not supported; use flex"),
    unsupported("clear-", "floats are not supported; use flex"),
    unsupported("z-", "stacking order follows document order"),
    unsupported("columns-", "multi-column layout is not supported yet"),
    unsupported(
        "object-",
        "use object-contain, object-cover, object-fill, object-none, object-scale-down or a keyword position such as object-top-left",
    ),
    unsupported(
        "list-",
        "list markers are not drawn; write the marker as a Text with role=\"label\" in a View with role=\"listitem\"",
    ),
    unsupported(
        "align-",
        "use align-top, align-middle, align-bottom or align-baseline",
    ),
    unsupported("table", "use the Table component"),
    unsupported("border-collapse", "use the Table component"),
    unsupported("border-separate", "use the Table component"),
    unsupported("border-spacing", "use the Table component"),
    unsupported("container", "use w-full or explicit print units"),
    unsupported("mix-blend-", "blend modes are not supported"),
    unsupported("bg-blend-", "blend modes are not supported"),
    unsupported("filter", "filters are not supported"),
    unsupported("contents", "display: contents is not supported"),
    unsupported("flow-root", "use block"),
    unsupported("sr-only", "visually hidden text is not supported yet"),
    unsupported("place-", "use items-*, justify-* and content-*"),
    // Safe and last-baseline alignment (Tailwind 4.1+).
    unsupported(
        "items-center-safe",
        "safe alignment is not supported yet; use items-center",
    ),
    unsupported(
        "items-end-safe",
        "safe alignment is not supported yet; use items-end",
    ),
    unsupported("items-baseline-last", "use items-baseline"),
    unsupported(
        "self-center-safe",
        "safe alignment is not supported yet; use self-center",
    ),
    unsupported(
        "self-end-safe",
        "safe alignment is not supported yet; use self-end",
    ),
    unsupported("self-baseline-last", "use self-baseline"),
    unsupported(
        "justify-center-safe",
        "safe alignment is not supported yet; use justify-center",
    ),
    unsupported(
        "justify-end-safe",
        "safe alignment is not supported yet; use justify-end",
    ),
    unsupported(
        "justify-baseline",
        "baseline distribution is not supported; use justify-start",
    ),
    unsupported(
        "content-center-safe",
        "safe alignment is not supported yet; use content-center",
    ),
    unsupported(
        "content-end-safe",
        "safe alignment is not supported yet; use content-end",
    ),
    unsupported(
        "content-baseline",
        "baseline distribution is not supported; use content-start",
    ),
    unsupported(
        "invisible",
        "visibility is not supported yet; use hidden to remove the box",
    ),
    unsupported(
        "collapse",
        "visibility is not supported yet; use hidden to remove the box",
    ),
    unsupported("inline-table", "use the Table component"),
    unsupported("justify-items-", "use items-* on grid children"),
    unsupported("justify-self-", "use self-*"),
    unsupported("mask-", "masks are not supported"),
    unsupported("fill-", "set SVG paint in the SVG markup"),
    unsupported("stroke-", "set SVG paint in the SVG markup"),
    unsupported("perspective", "transforms are not supported yet"),
    unsupported("origin-", "transforms are not supported yet"),
    unsupported("backface-", "transforms are not supported yet"),
    unsupported("zoom-", "zoom is not supported; use print units"),
    unsupported("brightness-", "filters are not supported"),
    unsupported("contrast-", "filters are not supported"),
    unsupported("grayscale", "filters are not supported"),
    unsupported("hue-rotate-", "filters are not supported"),
    unsupported("invert", "filters are not supported"),
    unsupported("saturate-", "filters are not supported"),
    unsupported("sepia", "filters are not supported"),
    unsupported(
        "auto-cols-",
        "implicit grid tracks are not supported yet; use grid-cols-*",
    ),
    unsupported(
        "auto-rows-",
        "implicit grid tracks are not supported yet; use grid-rows-*",
    ),
    unsupported(
        "grid-flow-",
        "grid auto-placement order is not supported yet",
    ),
    unsupported(
        "box-",
        "boxes always use border-box sizing, as with Tailwind's preflight",
    ),
    unsupported("tab-", "tab size is not supported yet"),
    unsupported("caption-", "use the Table component"),
    unsupported("underline-offset-", "underline offset is not supported yet"),
    unsupported(
        "decoration-solid",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-double",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-dotted",
        "decoration styles are not supported yet",
    ),
    unsupported(
        "decoration-dashed",
        "decoration styles are not supported yet",
    ),
    unsupported("decoration-wavy", "decoration styles are not supported yet"),
    unsupported(
        "decoration-auto",
        "decoration thickness is not supported yet",
    ),
    unsupported(
        "decoration-from-font",
        "decoration thickness is not supported yet",
    ),
    unsupported("overflow-x-", "per-axis overflow is not supported yet"),
    unsupported("overflow-y-", "per-axis overflow is not supported yet"),
    unsupported("bg-auto", "background images are not supported"),
    unsupported("bg-cover", "background images are not supported"),
    unsupported("bg-contain", "background images are not supported"),
    unsupported("bg-top", "background images are not supported"),
    unsupported("bg-bottom", "background images are not supported"),
    unsupported("bg-left", "background images are not supported"),
    unsupported("bg-right", "background images are not supported"),
    unsupported("bg-center", "background images are not supported"),
    unsupported("bg-repeat", "background images are not supported"),
    unsupported("bg-no-repeat", "background images are not supported"),
    unsupported("bg-clip-", "background clipping is not supported"),
    unsupported("bg-origin-", "background images are not supported"),
    unsupported("bg-fixed", "background images are not supported"),
    unsupported("bg-local", "background images are not supported"),
    unsupported("bg-scroll", "background images are not supported"),
    unsupported("bg-size-", "background images are not supported"),
    unsupported("bg-position-", "background images are not supported"),
    no_effect("overflow-auto"),
    no_effect("overflow-scroll"),
    no_effect("scrollbar-"),
    no_effect("placeholder-"),
    no_effect("contain-"),
    no_effect("content-none"),
    no_effect("@container"),
    no_effect("cursor-"),
    no_effect("select-"),
    no_effect("pointer-events-"),
    no_effect("transition"),
    no_effect("duration-"),
    no_effect("ease-"),
    no_effect("delay-"),
    no_effect("animate-"),
    no_effect("will-change-"),
    no_effect("touch-"),
    no_effect("scroll-"),
    no_effect("snap-"),
    no_effect("overscroll-"),
    no_effect("resize"),
    no_effect("appearance-"),
    no_effect("caret-"),
    no_effect("accent-"),
    no_effect("scheme-"),
    no_effect("field-sizing-"),
    no_effect("antialiased"),
    no_effect("subpixel-antialiased"),
    no_effect("not-sr-only"),
    no_effect("forced-color-adjust-"),
    // Boxes are always visible; stacking contexts matter for blend modes only.
    no_effect("visible"),
    no_effect("isolate"),
    no_effect("isolation-"),
];
