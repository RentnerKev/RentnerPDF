// Generated from core/src/ir.rs by `bun run ir:generate`. Do not edit.
// IR schema version: 1.

export type Document = { 
/**
 * IR version; must equal [`IR_VERSION`].
 */
v: number, meta?: Meta, pages: ReadonlyArray<Page>, 
/**
 * Document-local limits and exceptions for automatic hyphenation.
 */
hyphenation?: Hyphenation, 
/**
 * The columnar channel with the cells of data-driven tables.
 */
channel?: DataChannel, 
/**
 * Standards the PDF conforms to, at most one of each family, for
 * example `["pdf-a-3b"]`.
 */
standards?: ReadonlyArray<Standard>, 
/**
 * Files embedded in the PDF, in the order viewers list them.
 */
attachments?: ReadonlyArray<Attachment>, 
/**
 * Text and checkbox widgets on 1-based physical output pages. Within
 * each page they follow its links, in declaration order.
 */
formFields?: ReadonlyArray<FormField>, 
/**
 * The Factur-X / ZUGFeRD descriptor in the XMP metadata.
 */
facturX?: FacturX, 
/**
 * Writes a tagged PDF: a structure tree in reading order (headings,
 * paragraphs, lists, tables with their headers, figures with alt
 * text, links), with headers, footers, page numbers and decoration
 * marked as artifacts. Defaults to true for documents with form fields
 * and false otherwise. The standards `pdf-ua-1`,
 * `pdf-a-1a`, `pdf-a-2a` and `pdf-a-3a` imply it.
 */
tagged?: boolean, 
/**
 * Draws the boxes of the layout over the pages, with their padding and
 * margin, to find mistakes. The layout stays the same. The result has
 * a `DEBUG_LAYOUT` warning, and a `standards` entry makes it an error.
 */
debugLayout?: boolean, 
/**
 * How a PDF reader opens the document: the page, the zoom, the
 * arrangement of the pages, the sidebar and the print dialog.
 */
initialView?: InitialView, };

export type Hyphenation = { 
/**
 * Minimum length of a word before it can be hyphenated, from 0 to 256.
 * Omit for the engine's default.
 */
minWord?: number, 
/**
 * Minimum length before a hyphen, from 0 to 256. Omit for the language's default.
 */
minBefore?: number, 
/**
 * Minimum length after a hyphen, from 0 to 256. Defaults to an explicit
 * minimum before the hyphen or the language's default.
 */
minAfter?: number, 
/**
 * Whole Latin words, matched without regard to case while preserving
 * their accent spelling. U+00AD marks eligible breaks. An entry without
 * U+00AD suppresses automatic breaks in that word.
 */
exceptions?: ReadonlyArray<string>, };

export type InitialView = { 
/**
 * The page to show, counted from 1 over the whole document. Defaults
 * to the first page.
 */
page?: number, 
/**
 * `page` fits the whole page, `page-width` its width; a number is a
 * factor from 0.1 to 64, where 1 is 100%.
 */
zoom?: InitialZoom, 
/**
 * How the pages are arranged.
 */
layout?: InitialLayout, 
/**
 * `false` shows one page or spread at a time instead of scrolling
 * through all of them. Defaults to true.
 */
scroll?: boolean, 
/**
 * What the sidebar shows.
 */
sidebar?: InitialSidebar, 
/**
 * Whether the reader shows its print dialog.
 */
print?: boolean, };

export type InitialZoom = ZoomFit | number;

export type ZoomFit = "page" | "page-width";

export type InitialLayout = "single" | "spread" | "spread-after-cover";

export type InitialSidebar = "outline" | "thumbnails" | "attachments" | "none";

export type Meta = { title?: string, author?: string, subject?: string, keywords?: ReadonlyArray<string>, 
/**
 * Natural language of the document as a BCP 47 tag, for example `de-DE`.
 */
lang?: string, 
/**
 * Base direction of every page, like `dir` on HTML's root element;
 * nodes inherit it unless they set their own.
 */
dir?: Dir, 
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
creationDate?: string, 
/**
 * Custom XMP metadata: properties of the caller's own namespaces.
 */
xmp?: ReadonlyArray<XmpSchema>, 
/**
 * Date of the last change, in the form of `creationDate`, which it
 * defaults to.
 */
modificationDate?: string, };

export type XmpSchema = { 
/**
 * The namespace URI, for example `https://example.com/ns/archive/1.0/`;
 * unique in the document. The namespaces of the XMP schemas the engine
 * writes itself (Dublin Core, XMP Basic, Adobe PDF, PDF/A, PDF/UA,
 * Factur-X and the others of the XMP specification) are reserved.
 */
namespace: string, 
/**
 * The prefix in the XMP packet, for example `archive`: an XML name
 * without a colon, unique in the document. The prefixes of the
 * reserved namespaces, `xml` and `xmlns` are reserved.
 */
prefix: string, 
/**
 * A human-readable name of the schema in the PDF/A extension schema;
 * default `"<prefix> schema"`.
 */
name?: string, 
/**
 * The properties in the order they are written; at least one.
 */
properties: ReadonlyArray<XmpProperty>, };

export type XmpProperty = { 
/**
 * The property name, an XML name without a colon such as `recordId`;
 * unique in its schema.
 */
name: string, 
/**
 * The value: text, a number (`Integer` if it is whole, else `Real`), a
 * boolean or an ordered list of texts (`seq Text`).
 */
value: XmpValue, 
/**
 * What the property means. PDF/A-1 to PDF/A-3 need it for the PDF/A
 * extension schema; without a standard it is not written.
 */
description?: string, };

export type XmpValue = string | number | boolean | ReadonlyArray<string>;

export type Standard = "pdf-a-1a" | "pdf-a-1b" | "pdf-a-2a" | "pdf-a-2b" | "pdf-a-2u" | "pdf-a-3a" | "pdf-a-3b" | "pdf-a-3u" | "pdf-a-4" | "pdf-a-4f" | "pdf-a-4e" | "pdf-ua-1";

export type Attachment = { 
/**
 * Index of the file's bytes in the asset buffers passed next to the
 * JSON (D-06); an attachment needs a buffer no node uses.
 */
asset: number, 
/**
 * The file name viewers show and save the file as, for example
 * `factur-x.xml`; unique in the document.
 */
name: string, 
/**
 * MIME type, for example `text/xml` or `application/pdf`. Required by
 * PDF/A-3 and PDF/A-4.
 */
mimeType?: string, 
/**
 * A description viewers show next to the file. Required by PDF/A-3 and
 * PDF/A-4.
 */
description?: string, 
/**
 * How the file relates to the document (`/AFRelationship`); default
 * `Unspecified`. Written in PDF/A-3 and PDF/A-4 (PDF 2.0), whose
 * associated files carry it; other PDFs (PDF 1.7) have no associated
 * files.
 */
relationship?: Relationship, 
/**
 * The file's modification date, in the format of `meta.creationDate`.
 * The engine never reads the clock: without it the file has no date,
 * except in PDF/A-3 and PDF/A-4, which get the document's
 * `creationDate`.
 */
modificationDate?: string, };

export type FormField = Field & { 
/**
 * The number of the page, counted from 1.
 */
page: number, rect: FormRect, };

export type FormRect = { x: number, y: number, width: number, height: number, };

export type Field = { "type": "text", 
/**
 * Names the field in the data of the form; unique in the document and
 * without periods.
 */
name: string, 
/**
 * Says what to enter, for assistive technology and as a tooltip.
 */
label: string, value?: string, 
/**
 * Whether the text can have several lines.
 */
multiline?: boolean, 
/**
 * Lines that the field shows if nothing else sets its height: 1, or 3
 * with `multiline`. Only for fields in the layout.
 */
rows?: number, 
/**
 * Whether readers show dots instead of the characters. The PDF contains
 * the value as it is.
 */
password?: boolean, 
/**
 * The most characters that can be entered.
 */
maxLength?: number, 
/**
 * Whether the form needs a value before it is submitted.
 */
required?: boolean, 
/**
 * Whether readers refuse to change the value.
 */
readOnly?: boolean, } | { "type": "checkbox", 
/**
 * Names the field in the data of the form; unique in the document and
 * without periods.
 */
name: string, 
/**
 * Says what the box is about, for assistive technology and as a tooltip.
 */
label: string, checked?: boolean, 
/**
 * Whether the form needs the tick before it is submitted.
 */
required?: boolean, 
/**
 * Whether readers refuse to change the box.
 */
readOnly?: boolean, } | { "type": "radio", 
/**
 * Names the group in the data of the form. All choices of a group have
 * the same name.
 */
name: string, 
/**
 * The value of the group while this choice is selected; unique in the
 * group.
 */
value: string, 
/**
 * Says what this choice is, for assistive technology and as a tooltip.
 */
label: string, checked?: boolean, 
/**
 * Whether the form needs a choice before it is submitted. It applies to
 * the group if one of its choices has it.
 */
required?: boolean, 
/**
 * Whether readers refuse to change the group. It applies to the group if
 * one of its choices has it.
 */
readOnly?: boolean, 
/**
 * Says what the whole group is about, for assistive technology. It
 * applies to the group if one of its choices has it.
 */
groupLabel?: string, } | { "type": "select", 
/**
 * Names the field in the data of the form; unique in the document and
 * without periods.
 */
name: string, 
/**
 * Says what to choose, for assistive technology and as a tooltip.
 */
label: string, options: ReadonlyArray<FieldOption>, 
/**
 * The value of the option that is selected at first.
 */
value?: string, 
/**
 * Whether a value that is not in the list can be entered.
 */
editable?: boolean, 
/**
 * Whether the form needs a value before it is submitted.
 */
required?: boolean, 
/**
 * Whether readers refuse to change the value.
 */
readOnly?: boolean, } | { "type": "list", 
/**
 * Names the field in the data of the form; unique in the document and
 * without periods.
 */
name: string, 
/**
 * Says what to choose, for assistive technology and as a tooltip.
 */
label: string, options: ReadonlyArray<FieldOption>, 
/**
 * The values of the options that are selected at first.
 */
values?: ReadonlyArray<string>, 
/**
 * Whether several options can be selected.
 */
multiple?: boolean, 
/**
 * Options that the field shows if nothing else sets its height: up to 4.
 * Only for fields in the layout.
 */
rows?: number, 
/**
 * Whether the form needs a choice before it is submitted.
 */
required?: boolean, 
/**
 * Whether readers refuse to change the selection.
 */
readOnly?: boolean, } | { "type": "button", 
/**
 * Names the button; unique in the document and without periods. Only
 * scripts and other programs need it.
 */
name?: string, 
/**
 * The text on the button, unless a view has content of its own.
 */
label: string, action: ButtonAction, 
/**
 * Where `submit` sends the form: an `http` or `https` address.
 */
url?: string, };

export type FieldOption = string | LabeledOption;

export type LabeledOption = { 
/**
 * The value in the data of the form.
 */
value: string, 
/**
 * The text that readers show.
 */
label: string, };

export type ButtonAction = "reset" | "submit";

export type Relationship = "Source" | "Data" | "Alternative" | "Supplement" | "Unspecified";

export type FacturX = { 
/**
 * The profile of the invoice XML.
 */
conformanceLevel: FacturXLevel, 
/**
 * The attachment that holds the invoice XML; default `factur-x.xml`
 * (XRechnung in ZUGFeRD uses `xrechnung.xml`).
 */
documentFileName?: string, };

export type FacturXLevel = "MINIMUM" | "BASIC WL" | "BASIC" | "EN 16931" | "EXTENDED" | "XRECHNUNG";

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
letterhead?: Letterhead, 
/**
 * Content at the top of every page's content box, laid out at the
 * content width; placeholders in it show each page's values.
 */
header?: Node, 
/**
 * Content at the bottom of every page's content box.
 */
footer?: Node, 
/**
 * Overrides for the template's first page.
 */
first?: PageVariant, 
/**
 * Overrides for odd pages (page 1, 3, … of the document).
 */
odd?: PageVariant, 
/**
 * Overrides for even pages of the document.
 */
even?: PageVariant, 
/**
 * Overrides for the template's last page, the page where its content
 * ends.
 */
last?: PageVariant, 
/**
 * Restarts or restyles the page numbers from this template on.
 */
numbering?: PageNumbering, 
/**
 * Mirrors the margins for double-sided printing: on even pages of the
 * document, the left and right padding of the page swap places, so the
 * inner (binding) margin is on the right; headers, footers and content
 * keep their width and move with it. Default `false`.
 */
mirrorMargins?: boolean, children?: ReadonlyArray<Node>, 
/**
 * Index of an image or SVG in the asset buffers, drawn behind the
 * content of every page, above its background color. The `bg-*` classes
 * for size, position and repetition place it.
 */
background?: number, 
/**
 * Notes in the top right corner of the template's first page.
 */
notes?: ReadonlyArray<NoteNode>, };

export type PageVariant = { 
/**
 * The header of these pages; `null` for none.
 */
header?: Node | null, 
/**
 * The footer of these pages; `null` for none.
 */
footer?: Node | null, 
/**
 * The letterhead of these pages; `null` for none.
 */
letterhead?: Letterhead | null, };

export type PageNumbering = { 
/**
 * The number of the template's first page; without it, numbering
 * continues from the previous page. From 1.
 */
start?: number, 
/**
 * How `pageNumber` placeholders and the PDF page labels write the
 * numbers; default decimal.
 */
format?: PageNumberFormat, };

export type PageNumberFormat = "decimal" | "lower-roman" | "upper-roman" | "lower-alpha" | "upper-alpha";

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

export type NamedPageSize = "A0" | "A1" | "A2" | "A3" | "A4" | "A5" | "A6" | "B4" | "B5" | "Letter" | "Legal" | "Tabloid";

export type CustomPageSize = { width: number | string, height: number | string, };

export type Orientation = "portrait" | "landscape";

export type Dir = "ltr" | "rtl" | "auto";

export type Node = { "t": "view" } & ViewNode | { "t": "text" } & TextNode | { "t": "image" } & ImageNode | { "t": "svg" } & SvgNode | { "t": "table" } & TableNode;

export type ViewNode = { children?: ReadonlyArray<Node>, 
/**
 * Tailwind CSS v4 utility classes, for example `flex gap-4`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF: `section`, `article`, `part`, `div`,
 * `blockquote`, `caption`, `figure` (with `alt`), `list`, `listitem`,
 * `label`, `p`, `h1`–`h6`, `presentation` (no element of its own, the
 * default) or `artifact` (decoration: the subtree is left out of the
 * structure).
 */
role?: string, 
/**
 * Replacement text for assistive technology; describes a `figure`.
 */
alt?: string, 
/**
 * Language of this subtree as a BCP 47 tag.
 */
lang?: string, 
/**
 * Base direction of this subtree.
 */
dir?: Dir, 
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
href?: string, bookmark?: false | Bookmark, 
/**
 * Running markers set where the box starts (`{ name, value }`), shown
 * by `marker` placeholders in headers and footers.
 */
markers?: ReadonlyArray<MarkerSet>, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, 
/**
 * Makes the box a field of a form. Only a button has children.
 */
field?: Field, 
/**
 * The number of the first item of a `role="list"`, by default 1.
 */
start?: number, 
/**
 * Index of an image or SVG in the asset buffers, drawn behind the
 * content of the box, above its background color. The `bg-*` classes
 * for size, position and repetition place it.
 */
background?: number, 
/**
 * Notes in the top right corner of the box.
 */
notes?: ReadonlyArray<NoteNode>, };

export type TextNode = { 
/**
 * The text, or strings, inline spans and placeholders (`pageNumber`,
 * `totalPages`, `marker`) that the engine fills per page.
 */
text: TextContent, 
/**
 * Tailwind CSS v4 utility classes, for example `text-sm text-gray-600`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF: `p` (the default), `h1`–`h6`,
 * `caption`, `blockquote`, `code`, `listitem` (an item of a `list`),
 * `label` (a list item's bullet or number), `presentation` (the text
 * belongs to the enclosing element) or `artifact` (decoration, left out
 * of the structure).
 */
role?: string, 
/**
 * Language of this text as a BCP 47 tag.
 */
lang?: string, 
/**
 * Base direction of this text; `auto` detects it per line.
 */
dir?: Dir, 
/**
 * Replacement text for assistive technology.
 */
alt?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: false | Bookmark, 
/**
 * Running markers set where the text starts; a marker without a value
 * takes the text.
 */
markers?: ReadonlyArray<MarkerSet>, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, };

export type TextContent = string | ReadonlyArray<TextPart>;

export type TextPart = string | Placeholder | { "t": "span" } & InlineRun | { "t": "note" } & NoteNode;

export type InlineRun = { text: TextContent, 
/**
 * Tailwind CSS v4 utility classes for text and inline backgrounds.
 */
className?: string, 
/**
 * Typed inline style properties take precedence over `className`.
 */
style?: Style, 
/**
 * Structure role for tagged PDF: `span`, `strong`, `em` or `code`.
 */
role?: string, 
/**
 * A link target: `#id`, or an `http`, `https`, `mailto` or `tel` URI.
 */
href?: string, 
/**
 * Language of the span as a BCP 47 tag.
 */
lang?: string, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, };

export type NoteNode = { 
/**
 * Plain text; `\n` starts a new line.
 */
text: string, 
/**
 * The title above the text, often the name of the author.
 */
title?: string, 
/**
 * The color of the icon: a CSS color without transparency, for example
 * `gold` or `#fde68a`. Default is a yellow.
 */
color?: string, 
/**
 * Date of the last change, in the form of `meta.creationDate`. There is
 * no default, so the same input always gives the same bytes.
 */
date?: string, };

export type Placeholder = { "t": "pageNumber" } & PageNumberField | { "t": "pageReference" } & PageReferenceField | { "t": "totalPages" } & TotalPagesField | { "t": "marker" } & MarkerField;

export type PageNumberField = { 
/**
 * How the number is written; default the page template's
 * `numbering.format`, else decimal.
 */
format?: PageNumberFormat, };

export type PageReferenceField = { target: string, format?: PageNumberFormat, };

export type TotalPagesField = { 
/**
 * Default `document`.
 */
scope?: PageScope, 
/**
 * How the count is written; default decimal.
 */
format?: PageNumberFormat, };

export type PageScope = "document" | "section";

export type MarkerField = { 
/**
 * The marker's name, as content nodes set it (`markers`).
 */
name: string, 
/**
 * Which value: default `first`.
 */
select?: MarkerSelect, };

export type MarkerSelect = "first" | "last" | "start" | "first-except";

export type MarkerSet = { name: string, 
/**
 * The marker's value; a text node defaults to its text, other nodes
 * need one.
 */
value?: string, };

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
 * Structure role for tagged PDF: `figure` (the default) or
 * `artifact` for a decorative image, which needs no `alt`.
 */
role?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: false | Bookmark, 
/**
 * Running markers set where the image starts (`{ name, value }`),
 * shown by `marker` placeholders in headers and footers.
 */
markers?: ReadonlyArray<MarkerSet>, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, };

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
 * Structure role for tagged PDF: `figure` (the default) or
 * `artifact` for a decorative graphic, which needs no `alt`.
 */
role?: string, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: false | Bookmark, 
/**
 * Running markers set where the SVG starts (`{ name, value }`),
 * shown by `marker` placeholders in headers and footers.
 */
markers?: ReadonlyArray<MarkerSet>, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, 
/**
 * Paints a drawing of one filled path, such as a QR code, with the text
 * color of the node instead of its own.
 */
tinted?: boolean, };

export type Bookmark = { 
/**
 * The entry's text; text nodes default to their text, other nodes
 * need one.
 */
title?: string, 
/**
 * Nesting level from 1; defaults to the heading level of a heading,
 * else 1.
 */
level?: number, };

export type TableNode = { children?: ReadonlyArray<TableChild>, 
/**
 * Column descriptions in order. Columns without one (or tables
 * without `columns`) are `auto`; the column count is the larger of
 * this list and the widest row.
 */
columns?: ReadonlyArray<TableColumn>, 
/**
 * Classes every cell gets before its own `className`, including the
 * cells of generated running-total rows, for example `px-2 py-1`.
 */
cellClassName?: string, 
/**
 * Repeat the header rows at the top of every page the table spans.
 * Default `true`.
 */
repeatHeader?: boolean, 
/**
 * Repeat the footer rows at the bottom of every page the table spans.
 * Default `true`; with `false` they appear once, after the last body
 * row. Data tables: repeats the `totals` row, default `false` (it
 * holds the grand totals).
 */
repeatFooter?: boolean, 
/**
 * Carried-forward and brought-forward rows with the running sums of
 * the `sum` columns at every page break of the table.
 */
runningTotals?: RunningTotals, 
/**
 * Lets a body row taller than the space left on a page split across
 * pages: the content of each cell breaks like a block's and the row
 * continues below the repeated header. Rows with `break-inside-avoid`
 * stay whole when they fit on a page; rows that row spans join never
 * split. Default `false`: such a row moves to the next page whole.
 */
splitRows?: boolean, 
/**
 * Makes this a data-driven table with this many body rows, whose
 * cells the columns reference in the document's columnar channel
 * (`text` and `values`). Its `children` are element rows mixed in:
 * header rows before the header row built from the columns, body rows
 * where their `before` says, footer rows after the `totals` row.
 */
rows?: number, 
/**
 * Data tables: classes of every body row, for example `odd:bg-gray-50`;
 * `first:`, `last:`, `odd:` and `even:` count the body rows.
 */
rowClassName?: string, 
/**
 * Data tables: classes of the header row built from the columns'
 * `header`s, for example `font-bold border-b`.
 */
headerClassName?: string, 
/**
 * Data tables: a row after the body rows with the totals of the
 * `sum` columns.
 */
totals?: TableTotals, 
/**
 * Tailwind CSS v4 utility classes of the table box, for example `text-sm`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Structure role for tagged PDF: `table` (the default),
 * `presentation` for a table that only arranges content (its cells'
 * content belongs to the enclosing element) or `artifact`.
 */
role?: string, 
/**
 * Language of this subtree as a BCP 47 tag.
 */
lang?: string, 
/**
 * Base direction: `rtl` places the first column at the right.
 */
dir?: Dir, 
/**
 * Anchor name that links (`#id`) and the outline point to; unique in
 * the document.
 */
id?: string, bookmark?: false | Bookmark, 
/**
 * Running markers set where the table starts (`{ name, value }`),
 * shown by `marker` placeholders in headers and footers.
 */
markers?: ReadonlyArray<MarkerSet>, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, };

export type TableChild = { "t": "row" } & RowNode;

export type TableColumn = { 
/**
 * Points as a number, or `"auto"` (default; sized by the content),
 * a fraction of the free space such as `"1fr"`, a CSS length such as
 * `"30mm"`, or a percentage of the table width. A column is never
 * narrower than its longest word.
 */
width?: StyleLength, 
/**
 * Default text alignment of the column's cells; a cell's own classes win.
 */
align?: TextAlign, 
/**
 * Sum the cells' `value`s in the running totals.
 */
sum?: boolean, 
/**
 * How the cells' `value`s and the running sums are written.
 */
format?: NumberFormat, 
/**
 * Data tables: the row property the column shows, for messages.
 */
key?: string, 
/**
 * Data tables: the text of the column's header cell.
 */
header?: string, 
/**
 * Data tables: classes of the column's body cells, after the table's
 * `cellClassName`.
 */
className?: string, 
/**
 * Data tables: the column's text cells, `len` consecutive entries of
 * the channel's `ends` from `at`.
 */
text?: ChannelRange, 
/**
 * Data tables: the column's number cells in integer minor units,
 * `len` consecutive entries of the channel's `values` from `at`.
 */
values?: ChannelRange, 
/**
 * Data tables: the column's body cells as element cells, one per body
 * row, for content of their own (custom cell rendering). A cell
 * without children shows the column's text or value; cells take no
 * `colSpan`, `rowSpan` or `value`. Without `cells`, the column builds
 * text cells.
 */
cells?: ReadonlyArray<RowChild>, };

export type NumberFormat = { 
/**
 * Digits after the decimal separator, 0 to 18. Default 0.
 */
minorUnits?: number, 
/**
 * Decimal separator. Default `.`.
 */
decimal?: string, 
/**
 * Thousands separator. Default none.
 */
group?: string, 
/**
 * Text before the number, after the sign.
 */
prefix?: string, 
/**
 * Text after the number.
 */
suffix?: string, };

export type RunningTotals = { 
/**
 * Label of the row at the bottom of a page, for example `Übertrag`.
 */
carryForwardLabel: string, 
/**
 * Label of the row at the top of the next page.
 */
broughtForwardLabel: string, 
/**
 * Classes of both generated rows, for example `font-semibold bg-gray-100`.
 */
className?: string, };

export type RowNode = { children?: ReadonlyArray<RowChild>, 
/**
 * A header row: placed before the body rows and repeated on every page.
 */
header?: boolean, 
/**
 * A footer row: placed after the body rows and repeated on every page.
 */
footer?: boolean, 
/**
 * Tailwind CSS v4 utility classes. `odd:`, `even:`, `first:` and
 * `last:` count rows within their header, body or footer section.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Index of an image or SVG in the asset buffers, drawn behind the
 * content of the row, above its background color. The `bg-*` classes
 * for size, position and repetition place it.
 */
background?: number, 
/**
 * Data tables: a body row goes before data row `before` (0 to
 * `rows`); without it, after the last data row. Rows with the same
 * place keep their order.
 */
before?: number, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, };

export type RowChild = { "t": "cell" } & CellNode;

export type CellNode = { children?: ReadonlyArray<Node>, 
/**
 * Columns the cell spans, 1 to 1,000. Default 1.
 */
colSpan?: number, 
/**
 * Rows the cell spans within its section, 1 to 65,534. Default 1.
 */
rowSpan?: number, 
/**
 * A number in integer minor units (for example cents), at most
 * 2^53 - 1 in magnitude. A cell without children shows it with its
 * column's `format`; `sum` columns add it to the running totals.
 */
value?: number, 
/**
 * Tailwind CSS v4 utility classes, for example `px-2 align-top`.
 */
className?: string, 
/**
 * Typed style properties; they win over `className` like inline styles.
 */
style?: Style, 
/**
 * Index of an image or SVG in the asset buffers, drawn behind the
 * content of the cell, above its background color. The `bg-*` classes
 * for size, position and repetition place it.
 */
background?: number, 
/**
 * Structure role for tagged PDF: `th` for a header cell or `td` for a
 * data cell. Cells of header rows default to `th`, other cells to `td`.
 */
role?: string, 
/**
 * Header cells: the cells the header applies to. Default `col` in
 * header rows and `row` elsewhere.
 */
scope?: HeaderScope, 
/**
 * Language of this cell as a BCP 47 tag.
 */
lang?: string, 
/**
 * Base direction of this cell's content.
 */
dir?: Dir, 
/**
 * `data-*` attributes, named without their prefix. The PDF never
 * contains them; a live preview reports them for clicks.
 */
dataset?: Readonly<Record<string, string>>, 
/**
 * Notes in the top right corner of the cell.
 */
notes?: ReadonlyArray<NoteNode>, };

export type HeaderScope = "col" | "row" | "both";

export type TableTotals = { 
/**
 * For example `Total`.
 */
label?: string, 
/**
 * Classes of the totals row, for example `font-bold border-t`.
 */
className?: string, };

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
fontWeight?: number, fontStyle?: FontStyle, 
/**
 * Which missing outline font faces may be synthesized. Inherits from
 * the parent and defaults to `"none"`.
 */
fontSynthesis?: FontSynthesis, 
/**
 * Width of the face: condensed or expanded faces, the `wdth` axis of
 * variable fonts.
 */
fontStretch?: FontStretch, 
/**
 * Axis positions of variable fonts as CSS `font-variation-settings`,
 * for example `"'wght' 650, 'GRAD' 50"`, or `"normal"`.
 */
fontVariationSettings?: string, lineHeight?: LineHeight, letterSpacing?: StyleLength, textAlign?: TextAlign, textDecoration?: TextDecoration, textTransform?: TextTransform, 
/**
 * How spaces, tabs and line feeds collapse and whether lines wrap.
 */
whiteSpace?: WhiteSpace, 
/**
 * Where lines may break within words.
 */
wordBreak?: WordBreak, 
/**
 * Whether a word may break to prevent overflow.
 */
overflowWrap?: OverflowWrap, 
/**
 * Where words may be hyphenated; `auto` uses the patterns of the
 * node's `lang`.
 */
hyphens?: Hyphens, 
/**
 * How lines are chosen: `pretty` breaks the whole paragraph at once
 * (Knuth–Plass), `balance` evens out the line lengths.
 */
textWrapStyle?: TextWrapStyle, 
/**
 * The marker of the items of a `role="list"`: `"disc"`, `"circle"`,
 * `"square"`, `"decimal"`, `"decimal-leading-zero"`, `"lower-alpha"`,
 * `"upper-alpha"`, `"lower-roman"`, `"upper-roman"`, a quoted string such
 * as `"'→ '"`, or `"none"`.
 */
listStyleType?: string, 
/**
 * Whether the marker is in front of the item or starts its first line.
 */
listStylePosition?: ListStylePosition, breakBefore?: BreakBetween, breakAfter?: BreakBetween, breakInside?: BreakInside, widows?: number, orphans?: number, 
/**
 * How an image fills its content box.
 */
objectFit?: ObjectFit, 
/**
 * Where an image sits in its content box when it does not fill it.
 */
objectPosition?: ObjectPosition, 
/**
 * Vertical alignment of a table cell's content (rows pass theirs to
 * their cells); cells default to `middle`, as in HTML.
 */
verticalAlign?: VerticalAlign, };

export type StyleLength = number | string;

export type LineHeight = number | string;

export type FontStretch = number | string;

export type Display = "block" | "inline" | "inline-block" | "flex" | "inline-flex" | "grid" | "inline-grid" | "none";

export type FlexDirection = "row" | "row-reverse" | "column" | "column-reverse";

export type FlexWrap = "nowrap" | "wrap" | "wrap-reverse";

export type AlignItems = "start" | "end" | "flex-start" | "flex-end" | "center" | "baseline" | "stretch";

export type AlignSelf = "auto" | "start" | "end" | "flex-start" | "flex-end" | "center" | "baseline" | "stretch";

export type JustifyContent = "normal" | "start" | "end" | "flex-start" | "flex-end" | "center" | "space-between" | "space-around" | "space-evenly" | "stretch";

export type BorderStyle = "solid" | "dashed" | "dotted" | "double" | "hidden" | "none";

export type FontStyle = "normal" | "italic";

export type FontSynthesis = "none" | "weight" | "style" | "weight style";

export type TextAlign = "left" | "center" | "right" | "justify" | "start" | "end";

export type TextDecoration = "none" | "underline" | "overline" | "line-through";

export type TextTransform = "none" | "uppercase" | "lowercase" | "capitalize";

export type Hyphens = "none" | "manual" | "auto";

export type WhiteSpace = "normal" | "nowrap" | "pre" | "pre-line" | "pre-wrap" | "break-spaces";

export type WordBreak = "normal" | "break-all" | "keep-all";

export type OverflowWrap = "normal" | "break-word" | "anywhere";

export type TextWrapStyle = "auto" | "balance" | "pretty";

export type ListStylePosition = "outside" | "inside";

export type BreakBetween = "auto" | "avoid" | "avoid-page" | "page" | "left" | "right" | "column" | "all";

export type BreakInside = "auto" | "avoid" | "avoid-page" | "avoid-column";

export type ObjectFit = "fill" | "contain" | "cover" | "none" | "scale-down";

export type ObjectPosition = "center" | "top" | "bottom" | "left" | "right" | "top left" | "top right" | "bottom left" | "bottom right";

export type VerticalAlign = "baseline" | "top" | "middle" | "bottom" | "text-top" | "text-bottom" | "sub" | "super";

type ChannelRange = { at: number, len: number, };

type DataChannel = {
/**
 * Asset index of the text cells, concatenated as one UTF-8 buffer.
 */
text?: number,
/**
 * Asset index of one `u32` per text cell: where it ends in `text`,
 * in UTF-16 code units (JavaScript string lengths) from the start.
 * A cell starts where the previous one ends.
 */
ends?: number,
/**
 * Asset index of one `f64` per number cell: an integer in minor units
 * within ±(2^53 − 1), or NaN for an empty cell.
 */
values?: number, };
