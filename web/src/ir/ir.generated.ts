// Generated from core/crates/rentnerpdf/src/ir.rs by `bun run ir:generate`. Do not edit.

export type Document = { 
/**
 * IR version; must equal [`IR_VERSION`].
 */
v: number, meta?: Meta, pages: Array<Page>, };

export type Meta = { title?: string, author?: string, subject?: string, keywords?: Array<string>, 
/**
 * Natural language of the document as a BCP 47 tag, for example `de-DE`.
 */
lang?: string, 
/**
 * The application that created the content, for example `Billing 4.2`.
 * The producer is always `RentnerPDF` with its version.
 */
creator?: string, 
/**
 * Creation date, for example `2026-12-01T09:30:00Z`: a date
 * (`YYYY-MM-DD`) or a date and time (`THH:MM`, optional `:SS` and
 * fraction, which is dropped) with `Z` or an offset (`+01:00`). There is
 * no default, so the same input always gives the same bytes.
 */
creationDate?: string, };

export type Page = { size?: PageSize, orientation?: Orientation, 
/**
 * Tailwind CSS v4 utility classes for the page box, for example `p-page`
 * for the page margins or `bg-paper`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * A page of an existing PDF drawn behind the content of every page of
 * this template, for example company stationery.
 */
letterhead?: Letterhead, children?: Array<Node>, };

export type Letterhead = { 
/**
 * Index of the PDF file in the asset buffers passed next to the JSON
 * (D-06).
 */
asset: number, 
/**
 * Page of the PDF, from 0; default 0.
 */
page?: number, };

export type PageSize = NamedPageSize | CustomPageSize;

export type NamedPageSize = "A3" | "A4" | "A5" | "Letter" | "Legal";

export type CustomPageSize = { width: number, height: number, };

export type Orientation = "portrait" | "landscape";

export type Node = { "t": "view" } & ViewNode | { "t": "text" } & TextNode | { "t": "image" } & ImageNode | { "t": "svg" } & SvgNode;

export type ViewNode = { children?: Array<Node>, 
/**
 * Tailwind CSS v4 utility classes, for example `flex gap-4`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF, for example `section` (used from Phase 5).
 */
role?: string, 
/**
 * Language of this subtree as a BCP 47 tag.
 */
lang?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, 
/**
 * Makes the box a link: `#id` jumps to the node with that `id`; an
 * `http`, `https`, `mailto` or `tel` URI opens in the viewer's
 * application. Each page fragment of the box is clickable.
 */
href?: string, bookmark?: Bookmark, };

export type TextNode = { text: string, 
/**
 * Tailwind CSS v4 utility classes, for example `text-sm text-gray-600`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF, for example `h1` or `p` (used from Phase 5).
 */
role?: string, 
/**
 * Language of this text as a BCP 47 tag.
 */
lang?: string, 
/**
 * Replacement text for assistive technology.
 */
alt?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: Bookmark, };

export type ImageNode = { 
/**
 * Index of the image bytes in the asset buffers passed next to the
 * JSON; bytes never travel inside the IR (D-06).
 */
asset: number, 
/**
 * Replacement text for assistive technology.
 */
alt?: string, 
/**
 * Tailwind CSS v4 utility classes, for example `w-32 object-contain`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF, for example `artifact` for a
 * decorative image (used from Phase 5).
 */
role?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: Bookmark, };

export type SvgNode = { 
/**
 * Index of the SVG markup (UTF-8) in the asset buffers passed next to
 * the JSON (D-06).
 */
asset: number, 
/**
 * Replacement text for assistive technology.
 */
alt?: string, 
/**
 * Tailwind CSS v4 utility classes, for example `w-48 object-contain`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF, for example `artifact` for a
 * decorative graphic (used from Phase 5).
 */
role?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: Bookmark, };

export type Bookmark = { 
/**
 * The entry's text; text nodes default to their text, other nodes
 * need one.
 */
title?: string, 
/**
 * Nesting level from 1; defaults to the heading level of a heading,
 * else 1. `0` removes the node from the outline, for example a heading
 * that should not get an automatic entry.
 */
level?: number, };

export type Style = { display?: Display, width?: StyleLength, height?: StyleLength, minWidth?: StyleLength, minHeight?: StyleLength, maxWidth?: StyleLength, maxHeight?: StyleLength, padding?: StyleLength, paddingTop?: StyleLength, paddingRight?: StyleLength, paddingBottom?: StyleLength, paddingLeft?: StyleLength, margin?: StyleLength, marginTop?: StyleLength, marginRight?: StyleLength, marginBottom?: StyleLength, marginLeft?: StyleLength, flexDirection?: FlexDirection, flexWrap?: FlexWrap, flexGrow?: number, flexShrink?: number, flexBasis?: StyleLength, alignItems?: AlignItems, alignSelf?: AlignSelf, justifyContent?: JustifyContent, gap?: StyleLength, rowGap?: StyleLength, columnGap?: StyleLength, 
/**
 * A CSS track list, for example `"30mm 1fr auto"` or `"repeat(3, 1fr)"`.
 */
gridTemplateColumns?: string, gridTemplateRows?: string, 
/**
 * A CSS color: hex, `rgb()`, `hsl()`, `oklch()`, `oklab()`,
 * `color-mix()` or a basic named color.
 */
backgroundColor?: string, borderWidth?: StyleLength, borderColor?: string, borderStyle?: BorderStyle, borderRadius?: StyleLength, 
/**
 * 0 to 1.
 */
opacity?: number, color?: string, 
/**
 * A CSS font family list, for example `"Inter, sans-serif"`.
 */
fontFamily?: string, fontSize?: StyleLength, 
/**
 * 1 to 1000; 400 is normal, 700 bold.
 */
fontWeight?: number, fontStyle?: FontStyle, lineHeight?: LineHeight, letterSpacing?: StyleLength, textAlign?: TextAlign, textDecoration?: TextDecoration, textTransform?: TextTransform, breakBefore?: BreakBetween, breakAfter?: BreakBetween, breakInside?: BreakInside, widows?: number, orphans?: number, 
/**
 * How an image fills its content box.
 */
objectFit?: ObjectFit, 
/**
 * Where an image sits in its content box when it does not fill it.
 */
objectPosition?: ObjectPosition, };

export type StyleLength = number | string;

export type LineHeight = number | string;

export type Display = "block" | "inline" | "inline-block" | "flex" | "inline-flex" | "grid" | "inline-grid" | "none";

export type FlexDirection = "row" | "row-reverse" | "column" | "column-reverse";

export type FlexWrap = "nowrap" | "wrap" | "wrap-reverse";

export type AlignItems = "start" | "end" | "flex-start" | "flex-end" | "center" | "baseline" | "stretch";

export type AlignSelf = "auto" | "start" | "end" | "flex-start" | "flex-end" | "center" | "baseline" | "stretch";

export type JustifyContent = "normal" | "start" | "end" | "flex-start" | "flex-end" | "center" | "space-between" | "space-around" | "space-evenly" | "stretch";

export type BorderStyle = "solid" | "dashed" | "dotted" | "double" | "hidden" | "none";

export type FontStyle = "normal" | "italic";

export type TextAlign = "left" | "center" | "right" | "justify" | "start" | "end";

export type TextDecoration = "none" | "underline" | "overline" | "line-through";

export type TextTransform = "none" | "uppercase" | "lowercase" | "capitalize";

export type BreakBetween = "auto" | "avoid" | "avoid-page" | "page" | "left" | "right" | "column" | "all";

export type BreakInside = "auto" | "avoid" | "avoid-page" | "avoid-column";

export type ObjectFit = "fill" | "contain" | "cover" | "none" | "scale-down";

export type ObjectPosition = "center" | "top" | "bottom" | "left" | "right" | "top left" | "top right" | "bottom left" | "bottom right";
