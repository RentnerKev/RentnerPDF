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
    unsupported("text-shadow", "text shadows are not supported"),
    unsupported("drop-shadow", "filters are not supported; use shadow-*"),
    unsupported("blur", "filters are not supported"),
    unsupported("backdrop-", "filters are not supported"),
    unsupported("rotate-x-", "3D transforms are not supported"),
    unsupported("rotate-y-", "3D transforms are not supported"),
    unsupported("rotate-z-", "3D transforms are not supported; use rotate-*"),
    unsupported("scale-z-", "3D transforms are not supported"),
    unsupported("scale-3d", "3D transforms are not supported"),
    unsupported("translate-z-", "3D transforms are not supported"),
    unsupported("translate-3d", "3D transforms are not supported"),
    unsupported("transform-3d", "3D transforms are not supported"),
    unsupported(
        "transform-",
        "transform functions are not supported; use rotate-*, scale-*, skew-* and translate-*",
    ),
    unsupported(
        "fixed",
        "use Header and Footer inside the Page for content on every page",
    ),
    unsupported("sticky", "use repeat-header on tables"),
    unsupported("float-", "floats are not supported; use flex"),
    unsupported("clear-", "floats are not supported; use flex"),
    unsupported("z-", "stacking order follows document order"),
    unsupported(
        "object-",
        "use object-contain, object-cover, object-fill, object-none, object-scale-down or a keyword position such as object-top-left",
    ),
    unsupported(
        "list-image-",
        "images as list markers are not supported; use list-[...] with a string, or an Image in an item with flex",
    ),
    unsupported(
        "list-item",
        "a View or Text with role=\"listitem\" inside a View with role=\"list\" is a list item",
    ),
    unsupported(
        "align-",
        "use align-top, align-middle, align-bottom or align-baseline",
    ),
    unsupported("table", "use the Table component"),
    unsupported("border-spacing", "use the Table component"),
    unsupported("container", "use w-full or explicit print units"),
    unsupported("mix-blend-", "blend modes are not supported"),
    unsupported("bg-blend-", "blend modes are not supported"),
    unsupported("filter", "filters are not supported"),
    unsupported("contents", "display: contents is not supported"),
    unsupported("flow-root", "use block"),
    unsupported("sr-only", "visually hidden text is not supported yet"),
    // Last-baseline alignment (Tailwind 4.1+).
    unsupported("items-baseline-last", "use items-baseline"),
    unsupported("self-baseline-last", "use self-baseline"),
    unsupported(
        "justify-baseline",
        "baseline distribution is not supported; use justify-start",
    ),
    unsupported(
        "content-baseline",
        "baseline distribution is not supported; use content-start",
    ),
    unsupported(
        "place-content-baseline",
        "baseline distribution is not supported; use place-content-start",
    ),
    unsupported(
        "collapse",
        "collapsed table rows are not supported; use hidden to remove the box or invisible to keep its space",
    ),
    unsupported("inline-table", "use the Table component"),
    unsupported("mask-", "masks are not supported"),
    unsupported("fill-", "set SVG paint in the SVG markup"),
    unsupported("stroke-", "set SVG paint in the SVG markup"),
    unsupported("perspective", "3D transforms are not supported"),
    unsupported("backface-", "3D transforms are not supported"),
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
    unsupported("overflow-x-", "per-axis overflow is not supported yet"),
    unsupported("overflow-y-", "per-axis overflow is not supported yet"),
    unsupported("bg-clip-", "background clipping is not supported"),
    unsupported(
        "bg-origin-",
        "a background image always starts inside of the borders",
    ),
    unsupported(
        "bg-fixed",
        "a background image belongs to its box; use the `background` of the Page",
    ),
    no_effect("bg-local"),
    no_effect("bg-scroll"),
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
    // Stacking contexts matter for blend modes only.
    no_effect("isolate"),
    no_effect("isolation-"),
];
