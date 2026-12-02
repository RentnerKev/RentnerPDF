# 05 – TypeScript API, JSX/React and styling

Status: **Accepted (30.11.2026)** after Spikes E and F. Maintainer feedback that shaped this document: React and Tailwind-style `className` styling are central to the developer experience; a full React integration with hooks and context was evaluated; the own JSX runtime stays. Decisions: D-07 (API layers), D-08 (styling), D-22 (themes and design tokens), D-09 (React integration), D-10 (dynamic page content), D-23 (framework integration).

## Design principles

1. **It feels like React with Tailwind.** Components, props, `className`, `clsx`/`tailwind-merge`, Tailwind IntelliSense, hooks and context in React projects. A React developer should be productive without reading a styling manual.
2. **The idiomatic path is the fast path.** Performance never requires an uglier API: `className` strings are parsed and cached in Rust, documents cross the boundary once, and benchmarks measure the documented JSX/React + `className` usage, not hand-tuned raw IR.
3. **One boundary crossing per document.** The JS side produces a serializable document (the IR, see [04](04-architecture.md#document-ir-the-contract)) and hands it to Rust once.
4. **Everything is data.** The IR can be logged, snapshot-tested, cached and later produced from other languages.
5. **Typed first.** Every prop, unit and token is typed; Rust validation reports precise node paths and, in development, JSX source locations.
6. **No runtime dependencies.** The main package has zero `dependencies`. React integration uses the app's own `react`/`react-dom` as optional peer dependencies.

## D-07 – API layers

| Layer                                                      | Who uses it                                                                                     | Dependencies                                 |
| ---------------------------------------------------------- | ----------------------------------------------------------------------------------------------- | -------------------------------------------- |
| **Own JSX runtime** (`jsxImportSource: '@rentnerkev/pdf'`) | Node/Bun services without React, maximum performance, zero dependencies                         | None                                         |
| **React components** (`@rentnerkev/pdf/react`)             | React, TanStack Start, Next.js projects: hooks, context, Suspense, the app's existing JSX setup | App's `react` + `react-dom` (optional peers) |
| **Factories** (`view({ className }, [...])`)               | Programmatic generation, other tools, tests; the canonical builder both JSX paths compile to    | None                                         |
| **`canvas` node**                                          | Custom vector drawing (charts, barcodes) inside a laid-out box                                  | None                                         |

**Recommendation:** JSX (own runtime and React) is the primary documented API; factories are the low-level layer underneath. No fluent builder. Both JSX paths use the **same component names and prop types** (`Document`, `Page`, `View`, `Text`, `Image`, `Svg`, `Table`, `Link`, …), so switching between them is an import change.

**Decision (30.11.2026):** Accepted. [Spike E](spikes/e-react-integration.md) verified shared prop types (generic over the node type, with a type-level equality test) and one scenario body for both JSX paths.

### Own JSX runtime

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import {
    createEngine,
    Document,
    Page,
    View,
    Text,
    Table,
    PageNumber,
    TotalPages,
} from '@rentnerkev/pdf'

const engine = await createEngine({ fonts, theme })

function Invoice({ data }: { data: InvoiceData }) {
    return (
        <Document title={`Invoice ${data.number}`} lang="de-DE">
            <Page
                size="A4"
                className="px-[20mm] py-[15mm]"
                footer={
                    <Text className="text-xs text-right text-muted">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <View className="flex flex-row items-start justify-between mb-8">
                    <Text role="h1" className="text-2xl font-bold text-brand">
                        Invoice
                    </Text>
                </View>
                <Table
                    data={data.items}
                    columns={invoiceColumns}
                    repeatHeader
                    className="text-sm"
                    rowClassName="odd:bg-gray-50"
                />
            </Page>
        </Document>
    )
}

const pdf: Uint8Array = await engine.render(<Invoice data={data} />)
```

Own-runtime features beyond plain JSX:

- **Lazy element tree:** components are evaluated during `render()`, which allows `async` components (load data inside a component).
- **Lightweight context:** `createContext` / `useContext` with React-compatible naming, without React. Context must be read before the first `await` in an async component (documented constraint).
- **Dev runtime:** `jsx-dev-runtime` records file/line for error messages; production builds use `jsx-runtime` automatically.

Implementation details settled in Phase 1 step 5a (`web/src/jsx`, `web/src/components`, `web/src/ir/factories.ts`):

- **Entry points:** `@rentnerkev/pdf/jsx-runtime` exports `jsx`, `jsxs` and `Fragment`; `@rentnerkev/pdf/jsx-dev-runtime` exports `jsxDEV` and `Fragment`. Both export the `JSX` namespace: no intrinsic elements, `key` is accepted and ignored, and `ElementType` allows `async` components. `jsx(type, props)` checks `props` against the component, so code without a JSX transform (the benchmark harness) calls it directly.
- **Elements and factories:** an element is a plain object `{ $$typeof, type, props, source? }` (`isElement()`). Rendering evaluates the built-in components `Document`, `Page`, `View` and `Text` into the factories `document()`, `page()`, `view()` and `text()`; unset props are left out and the IR is identical to factory-built IR. `renderToIr(element)` / `renderToIrSync(element)` return it for logging and snapshots. `text('Hello')` and `text({ className }, 'Hello')` are both accepted.
- **Evaluation:** synchronous until a component returns a promise. Async siblings start together and keep document order; promises are valid children. `renderSync()` and `renderToIrSync()` fail with `INVALID_DOCUMENT` and name the async component.
- **Context:** `createContext(defaultValue)`; provide with `<Ctx value>` or `<Ctx.Provider value>`. `useContext` throws outside rendering and after the first `await` of an async component; the elements an async component returns still see its providers.
- **Tree rules (IR v0):** the root renders exactly one `Document`; its children are `Page`s; `Page` and `View` contain `View` and `Text`. Text belongs inside `Text`; whitespace-only text between boxes is ignored, like collapsible white space between CSS blocks. `Text` concatenates strings and numbers, including those returned by components. Nested elements inside `Text` fail with `INVALID_DOCUMENT` until inline runs (`Span`) arrive. Violations are `INVALID_DOCUMENT` errors with the JSX source of the offending element.
- **Errors:** errors thrown by components propagate unchanged. They and RentnerPDF's own evaluation errors get a `componentStack` property (innermost first, with JSX locations), like React's component stack.
- **Source locations:** the dev runtime keeps the `{ fileName, lineNumber, columnNumber }` that TypeScript (`react-jsxdev`), esbuild/Vite and Babel pass. Bun's transpiler passes none, so the dev runtime captures the call site with `Error.captureStackTrace` (about 0.2 µs per element in Bun) and parses it only when an error or warning needs it. Bun uses the dev runtime for `"jsx": "react-jsxdev"` or a pragma without a `jsx` setting, and the production runtime for `"jsx": "react-jsx"`. Engine errors and warnings with an IR path get the `source` of the deepest element along that path (`RentnerPdfError.source`, `RenderWarning.source`). The production runtime records nothing.
- **Engine:** `render`, `renderDetailed` and `renderSync` accept an element or an IR document (`RenderInput`). The convenience `render()` creates the default engine (bundled Noto Sans, default options) on first use and reuses it; a failed creation is retried on the next call.
- **Shared prop types:** `DocumentProps<TNode>`, `PageProps<TNode>`, `ViewProps<TNode>` and `TextProps<TNode>` (`web/src/components/Types/props.ts`) are generic over the node type; the `…Attributes` types are the same props without children and are what the factories take. A type test asserts that the non-node props do not depend on `TNode`, so the React components of Phase 3 reuse them.

Implementation details settled in Phase 1 step 5b (`web/src/components`, `web/src/ir`, `web/src/engine`, `web/src/wasm`):

- **`Image`:** `<Image src alt className style role />` and `image({ src, … })`. `src` is the file's bytes, `Uint8Array` (Node's `Buffer` included) or `ArrayBuffer`; strings fail with `INVALID_DOCUMENT` at `….src`. PNG, JPEG, GIF (first frame) and WebP are recognized by their signature; anything else is `UNSUPPORTED_IMAGE` at the node's path, also for pixel data that cannot be decoded while writing. An image takes no children. It sizes like an HTML `<img>` with Tailwind's preflight (`display: block; max-width: 100%; height: auto`): natural size with one image pixel per CSS pixel (0.75 pt; DPI metadata is ignored, as in browsers), at most its container's width, one given dimension (or min/max size) scales the other by the aspect ratio. With both sizes set, `object-fill` (default), `object-contain`, `object-cover`, `object-none` and `object-scale-down` and the keyword positions `object-center`, `object-top`, … `object-bottom-right` place it; typed `style` has `objectFit` and `objectPosition` (`'top left'`, …). Arbitrary positions (`object-[25%_75%]`) and `aspect-*` are `UNSUPPORTED_CLASS` warnings for now. Images are atomic: they never split and move to the next page whole; one taller than a page is placed alone and overflows it.
- **Asset channel (D-06):** the TypeScript documents (`DocumentInput`, `NodeInput`, `ImageNodeInput` in `ir/Types/input.ts`) are the generated IR with `src` bytes instead of the wire field `asset`. Before a render, the encoder (`engine/encode.ts`) replaces every `src` with an index into a list of asset buffers that crosses the boundary next to the UTF-8 JSON. The same buffer object used by several images is sent once (deduplicated by identity); the PDF writer additionally embeds equal image bytes once. Subtrees without images are not copied. `renderToIr()` returns the TypeScript form with the bytes.
- **`PageBreak` and `Keep`:** sugar over the break utilities. `<PageBreak />` (`pageBreak()`) is an empty view with `break-after-page`: the following content starts on a new page; at the end of the content it adds no page, and as the very first content it leaves the first page empty, as in CSS. `<Keep>` (`keep(attributes, children)`) is a view with `break-inside-avoid` around its children, plus `break-after-avoid` with `withNext`; its own `className` comes after these classes and can override them. Both work where forced breaks work: between blocks and flex-column items.
- **Tree rules (IR v0, update of step 5a):** `Page`, `View` and `Keep` contain `View`, `Text`, `Image`, `PageBreak` and `Keep`; `Image` and `PageBreak` take no children (whitespace is ignored).
- **Backends:** `createEngine({ backend })` takes `'auto'` (default), `'native'` or `'wasm'`; `engine.backend` tells which one runs. `auto` uses the native addon when it loads and falls back to the WebAssembly engine with a one-time `console.warn`; errors of the engine itself (an unsupported font) never trigger a fallback. Without either engine the error is an `AggregateError` with both causes. The WebAssembly engine renders on the calling thread: `render()` and `renderDetailed()` return promises for API parity but block the thread while the engine works, and `renderSync()` works on both backends. Offloading to a worker is a later step. Both backends produce identical bytes for the same input.
- **WebAssembly loading:** the engine is wasm-bindgen's `--target web` output, the one variant that runs unchanged in Node.js, Bun, browsers and Cloudflare Workers (it takes the module as bytes, a `WebAssembly.Module` or a URL). It ships as `@rentnerkev/pdf-wasm`, declared as an optional exact-version peer of `@rentnerkev/pdf` so pnpm and Yarn let the main package import it. The loader (`wasm/loader.ts`) tries `RENTNERPDF_WASM_PATH` (path of `rentnerpdf_wasm.js`), the local build from `bun run build:wasm` and the package, instantiates once per realm and reads the `.wasm` file next to the glue in Node.js and Bun. `createEngine({ wasmModule })` passes the module explicitly, for example a `WebAssembly.Module` imported in a Worker; it replaces the planned `@rentnerkev/pdf/wasm` entry for now. The default fonts are read (Node.js, Bun) or fetched next to the compiled code and registered as bytes. A trap of the WebAssembly module (a Rust panic or a stack overflow) fails its call with `INTERNAL` and instantiates the module again (07 – Security, "Binding-side rules"); every WASM engine of the realm is created again with its options and fonts on its next call. Documents are checked against `maxInputBytes` and `maxAssetBytes` before they are copied into WebAssembly memory. Browser and `workerd` conditional exports of the main package, which keep `node:` imports out of those bundles, are still open (Phase 3 round 2 moved them on). Since that round the native loader creates its `require` on first use, so a browser bundle of the main entry loads with Bun's bundler (which replaces `node:` modules with empty ones) and renders with `backend: 'wasm'`; the playground bundles it this way, with the WASM glue in `pkg/` and the fonts in `../fonts/` next to the bundle, where the loaders look for them.

Implementation details settled in Phase 2 round 1, tables (`web/src/components`, `web/src/ir`, `core/crates/rentnerpdf/src/table.rs`, `src/layout/table`):

- **Tree rules (IR v0, update of Phase 2 round 1):** `Page`, `View`, `Keep`, `Link` and `Cell` contain `View`, `Text`, `Image`, `Svg`, `Table`, `Link`, `Anchor`, `PageBreak` and `Keep`; `Table` contains `Row`s and `Row` contains `Cell`s; `Image`, `Svg`, `Anchor` and `PageBreak` take no children.
- **Element-based tables:** `<Table>` holds `<Row>`s, a row holds `<Cell>`s, a cell holds content nodes; factories `table()`, `row()`, `cell()`. Strings and numbers directly inside a `Cell` become one text node styled by the cell (`<Cell className="font-bold">Total</Cell>`); mixing them with elements needs `<Text>`. `Row` belongs directly in `Table` and `Cell` in `Row`, otherwise `INVALID_DOCUMENT` with the JSX source. Shared prop types: `TableProps<TNode>`, `RowProps<TNode>`, `CellProps<TNode>` (and their `…Attributes`).
- **IR v0:** node `{ t: 'table', columns?, cellClassName?, repeatHeader?, repeatFooter?, runningTotals?, className?, style?, role?, lang?, children?: { t: 'row', header?, footer?, className?, style?, children?: { t: 'cell', colSpan?, rowSpan?, value?, className?, style?, role?, lang?, children? }[] }[] }`. IR paths use `children` throughout (`pages[0].children[2].children[1].children[0]`). Decoding rejects a row that is both header and footer, `colSpan` outside 1–1,000, `rowSpan` outside 1–65,534, values beyond ±(2^53 − 1), `minorUnits` above 18, running totals without a `sum` column (`INVALID_DOCUMENT`) and more than 1,000 columns (`LIMIT_EXCEEDED`); rows and cells count against the node and depth limits.
- **Sections:** header rows come first and footer rows last, whatever their position among the children (like `thead`/`tfoot`). `repeatHeader` and `repeatFooter` default to `true`: header rows open and footer rows close every page the table spans; with `false` they appear once, at the start or after the last body row. `first:`, `last:`, `odd:` and `even:` count rows within their section, so `odd:bg-gray-50` stripes the body from its first row; page breaks do not restart the count.
- **Columns:** `columns` describes each column: `width` (points as a number, `'auto'` (default), `'1fr'`, a CSS length such as `'30mm'`, a percentage of the table's content width, `'min-content'`, `'max-content'`), `align` (default text alignment of the column's cells; a cell's classes win), `sum` and `format`. The column count is the larger of `columns` and the widest row. The table fills its container's width (like a block box) unless its style sets one; `gap-x-*`/`gap-y-*` separate cells. Invalid widths are `INVALID_VALUE` warnings at `….columns[i].width` and fall back to `auto`.
- **Cells:** `cellClassName` holds classes every cell gets before its own (`px-2 py-1`), including the generated total rows. Cells are block boxes stretched to their row; `align-top`, `align-middle` (default, as in HTML), `align-bottom` and `style.verticalAlign` place the content (a row's alignment applies to its cells; `baseline` and the text keywords align at the top for now). A row's vertical padding and borders add to its height; its horizontal padding has no effect. Borders do not collapse yet: use `border-b` on rows or cells for rules.
- **Numbers (D-10):** `value` is an integer in minor units (cents). A cell with a `value` and no children shows it with its column's `format` `{ minorUnits, decimal, group, prefix, suffix }` (`123456` → `1.234,56 €`, negative values start with `-`); without a format it prints the integer. The formatter is a small pattern formatter, not a locale database.
- **Running totals:** `runningTotals: { carryForwardLabel, broughtForwardLabel, className? }` adds, where the table breaks, a carried-forward row with the sum of the `value`s of all body rows so far in every `sum: true` column, and a brought-forward row with the same sums below the header on the next page. The label spans the columns before the first `sum` column. Both rows take `cellClassName`, the columns' alignment and `runningTotals.className`; their sums are shaped per page after pagination.
- **Shared with round 2 (D-09):** the data-driven `data`/`columns` API keeps these column fields (`width`, `align`, `sum`, `format`) and adds `key`, `header` and cell renderers; its rows will feed the same table layout and running totals through the columnar channel.

Implementation details settled in Phase 2 round 1, graphics and navigation (`web/src/components`, `web/src/ir`, `web/src/engine`; Rust `assets`, `navigation`, `metadata`):

- **`Svg`:** `<Svg src alt className style role />` and `svg({ src, … })`. `src` is SVG markup as a string or the bytes of an `.svg` file (UTF-8); the encoder sends it through the asset channel like image bytes (one buffer per string value or buffer object). IR node `{ t: 'svg', asset }`. The engine converts it with its own SVG converter (since Phase 7, replacing usvg and krilla-svg; [07 – Security](07-security.md#d-14--resource-limits)) into vector content of the display list: PDF paths, shadings, clip paths, images and text. Text in the SVG is shaped by the engine's own text pipeline with its registered fonts (font fallback and bidi included; generic families such as `sans-serif` map to the default family) and stays real, extractable text. An SVG is a replaced box like an `Image`: natural size from its `width`/`height` (or `viewBox`) with one user unit per CSS pixel, Tailwind's preflight, atomic for pagination. In a box of another aspect ratio it follows its own `preserveAspectRatio` (default `xMidYMid meet`: contained and centered; `slice` covers, `none` stretches) unless `object-fit`/`object-position` classes or styles say otherwise. Nothing outside the markup is loaded: no files, URLs or system fonts; raster images inside must be `data:` URLs (PNG, JPEG, GIF, WebP) and count against the per-image and render-wide pixel budgets before decoding; SVG documents nested as images are not drawn; gzip-compressed SVGZ is rejected. Every element instance (`<use>` copies included), every 32 path segments and every 32 gradient stops per painted element count against `Limits::max_svg_elements` (200,000), the SVG's text against `maxTextBytes`; reference cycles, instances nested deeper than 256 levels and clip paths nested deeper than 16 are refused ([07 – Security](07-security.md#d-14--resource-limits)). Invalid markup and reference cycles fail with `UNSUPPORTED_IMAGE` at the node's path, oversized SVGs with `LIMIT_EXCEEDED`.
    - **Supported subset:** `svg` (also nested) with `viewBox` and `preserveAspectRatio`, `g`, `a`, `switch` (its first child), `defs`, `use` and `symbol`; `path` (all commands; an arc is at most four cubic curves), `rect` (with `rx`/`ry`), `circle`, `ellipse`, `line`, `polyline`, `polygon`; `transform`; fill (`fill-rule`, `fill-opacity`), stroke (width, caps, joins, miter limit, `stroke-dasharray`/`-dashoffset`, opacity), `opacity` on groups, shapes, images and text spans, `display`, `visibility`; colors as names, hex, `rgb()`/`rgba()`, `hsl()`/`hsla()`, `currentColor` and `transparent`; paints `none`, colors and `url(#id)` with a fallback color; `linearGradient` and `radialGradient` (both units, `gradientTransform`, `spreadMethod` pad/reflect/repeat, `href` inheritance); `clipPath` (both units, nested; a single unclipped shape becomes a PDF clip path and other clip paths use an alpha mask); `image` with `data:` URLs; `text`, `tspan` and `a` inside text with `x`/`y`/`dx`/`dy` (first value), `font-family`, `font-size`, `font-weight`, `font-style`, `letter-spacing`, fill, stroke, `text-anchor` and `xml:space`; presentation attributes, `style` attributes and `<style>` sheets with type, class, id and universal selectors, compounds of them, the descendant and child combinators and `!important`.
    - **Unsupported:** filters, masks, markers, patterns (their fallback color paints), `foreignObject`, animation, text on a path, individual span clips, per-character positions (`x`/`y`/`dx`/`dy` lists, `rotate`), `textLength`, baseline alignment, blend modes, `vector-effect`, `paint-order`, vertical text, text decoration, external references and CSS beyond the subset (at-rules, attribute selectors, pseudo-classes, sibling combinators). The SVG is drawn without them and every feature it uses is one **`UNSUPPORTED_SVG_FEATURE`** warning (Rust `WarningCode::UnsupportedSvgFeature`) at the node's path; `strict` makes it an `UNSUPPORTED_IMAGE` error. SVG-in-OpenType color glyphs never went through the SVG path: krilla draws such fonts' glyphs from their outlines, COLR or bitmap tables.
- **`Link` and `Anchor`:** `<Link href>` (`link({ href, … }, children)`) is a view with `href` around its children; every page fragment of the box becomes a link annotation. `href` is `#id` (a named destination in the document) or an `http`, `https`, `mailto` or `tel` URI; other schemes (`javascript:`, `file:`) and relative paths fail with `INVALID_DOCUMENT` at `….href`, and so does `#id` without a node of that id. Links inside a paragraph need inline runs (`Span`, later); a `Link` wraps boxes. Links to `display: none` nodes are left out.
- **Anchors (`id`):** `id` on `View`, `Text`, `Image`, `Svg`, `Table` (and `<Anchor id />`, an empty view) names the top left corner of the node's first fragment as a PDF named destination. Every id is registered, linked or not, so `invoice.pdf#terms` from another document works. Ids are unique (`INVALID_DOCUMENT` at the second `….id`) and not empty.
- **Outline (decided):** text nodes with a heading role (`role="h1"` … `"h6"`) become bookmarks automatically, titled with their text (white space collapsed) and nested by heading level in document order, like the outline HTML-to-PDF tools build. `bookmark` on any content node adds or changes an entry: a string sets the title, `{ title, level }` both; `false` keeps a heading out of the outline (IR: `bookmark: false` since 02.12.2026, before `{ level: 0 }`, which is now an error). Views, images and SVGs need a title. Entries point at the node's first fragment. Rationale: headings carry the structure already (and drive tagged PDF in Phase 5), so business documents get a useful outline without extra props, while invoices without heading roles get none.
- **`Document` metadata:** `title`, `author`, `subject`, `keywords`, `lang` and now `creator` (the producing application; the PDF producer is always `RentnerPDF <version>`) and `creationDate` (`Date`, stored in UTC, or an ISO 8601 string `YYYY-MM-DD[THH:MM[:SS[.fff]][Z|±HH:MM]]`, validated at `meta.creationDate`). There is no default date: the engine never reads the clock, so the same input keeps producing the same bytes. krilla writes the date as creation and modification date.
- **Letterhead:** `<Page letterhead={{ src, page }}>` draws page `page` (from 0, default 0) of an existing PDF behind the content of every page the template creates, at its own size from the top left corner, above the `bg-*` color and below the content; padding is unaffected. Only the page's content and resources are embedded (as a form XObject, once per document), not its annotations, outline or metadata. Files that are not PDFs, cannot be parsed, are encrypted or have no pages fail with `UNSUPPORTED_IMAGE` at `pages[i].letterhead`; a missing page with `INVALID_DOCUMENT` at `….letterhead.page`. Page templates (first/following pages with different stationery) arrive with round 2.
- **Images:** JPEGs pass through byte for byte (tested); PNGs with alpha get a soft mask; GIFs use their first frame; fit modes and keyword positions work as described for `Image` and now also for `Svg`. The pixel limit is checked on the file header before anything is decoded.
- **Asset cache:** `createEngine({ cache: { imageBytesMax } })` sets the engine-scoped cache of decoded images, converted SVG drawings and letterhead PDFs (default 64 MiB, `0` disables it, at most 4 GiB). Entries are found by content, so the same logo read from disk for every invoice is decoded once; output bytes are identical with and without the cache. `shapedRunsMax` remains a Phase 4 option.

Implementation details settled in Phase 2 round 2, page templates and diagnostics (`web/src/components`, `web/src/ir`, `web/src/jsx`, `web/src/engine`; Rust `ir/template.rs`, `ir/fields.rs`, `layout/template.rs`, `layout/fields.rs`, `layout/regions.rs`, `diagnostic.rs`):

- **Headers and footers:** `<Page header={…} footer={…}>` (`page({ header, footer }, children)`) takes one element each; several elements (a fragment) become a view around them. A header sits at the top and a footer at the bottom of every page's content box, inside the page padding, at the content width; the content takes the space between them. They inherit the page's text styles and may contain anything content may (images, tables, links, which are clickable on every page), but no markers. They are laid out on their own: the space they need is reserved on every page of their variant (the tallest they get on any page), and a header or footer whose texts have placeholders is laid out again for every page with that page's values. Strings directly in `header`/`footer` need a `Text`, like elsewhere. A header and footer that leave no room for content fail with `INVALID_DOCUMENT` at `pages[i].header`.
- **Template variants:** `first`, `odd`, `even` and `last` take `{ header?, footer?, letterhead? }`; `null` (or an empty fragment) removes the template's one on those pages. Each field comes from the first variant that sets it in the order `last`, `first`, `odd`/`even`, then the template, so a single-page template gets both `first` and `last`. `first` is the template's first page, `last` the page where its content ends, `odd`/`even` count the pages of the whole document from 1. When the rest of the content does not fit the last page's own content area (a taller closing footer), the page before ends where that area would end and the content continues on a new last page; so with a `last` variant, more content can occasionally mean one page less. IR: `Page.header?`, `footer?`, `first?`, `odd?`, `even?`, `last?` with `{ header?: Node | null, footer?: Node | null, letterhead?: Letterhead | null }`; paths `pages[0].first.footer.children[1]`.
- **Sections and numbering:** every `Page` template is a section. Page numbers count from 1 over the document; `numbering={{ start, format }}` restarts them at the template's first page (`start` from 1 to 999,999,999) and sets their format: `'decimal'` (default), `'lower-roman'`, `'upper-roman'` (1–3,999, decimal beyond, like CSS counters), `'lower-alpha'`, `'upper-alpha'` (`a`–`z`, then `aa`, `bb`, as in PDF page labels). As soon as one template sets `numbering`, the PDF gets `/PageLabels` with every page's number, so viewers show the printed numbers.
- **Placeholders (D-10):** `<PageNumber format? />`, `<TotalPages scope? format? />` (`scope: 'document'` (default) or `'section'`) and `<Marker name select? />` go inside `Text` (or a `Cell`'s text) and become IR placeholders: `text: ["Page ", { t: "pageNumber" }, " of ", { t: "totalPages" }]`; plain text stays a string. Factories: `pageNumber()`, `totalPages({ scope })`, `marker({ name, select })` inside `text([...])`. The engine shapes them as real text (extractable, deterministic). In headers and footers they show each page's values. In the content they show the values of the page where the text is painted; a paragraph split across pages keeps the values of its first page. Text with placeholders in the content is first measured with estimates (the template's first page number, the number of templates, a marker's first value) and the document is laid out again when the values differ, at most three passes; after that the last values are painted at the laid-out width.
- **Markers (like CSS `string-set`/`string()`):** `marker` on `Text` (a name takes the text as value: `marker="chapter"`, or `{ name, value }`, or a list) and on `View`, `Link` and `Keep` (`{ name, value }`, a value is required) sets a running marker where the node's first fragment starts, including inside rows and cells painted whole. `<Marker select>` shows on a page: `first` (default), the first value set on the page, else the one in effect where the page starts; `last`, the last value set on the page, else the one in effect; `start`, the value in effect at the top of the page (a value set before any other content counts); `first-except`, empty on pages that set the marker. Before the first value a marker is empty. IR: `markers: [{ name, value? }]` on view and text nodes; markers in headers and footers, empty names and views without a value are `INVALID_DOCUMENT`.
- **Wrap diagnostics.** `renderDetailed()` returns `diagnostics: { pageIndex, path, reason, message, source? }[]` in pagination order. `pageIndex` starts at 0 and identifies the page where the node was forced or the page it could not stay on. `reason` is one of `KEEP_WITH_NEXT`, `KEEP_TOGETHER`, `KEEP_TOGETHER_TOO_TALL`, `WIDOWS_ORPHANS`, `DOES_NOT_FIT` (including a table row at a table break) and `FORCED_OVERSIZE`. `source` is the JSX location of the deepest element along the path, as for warnings. In Rust, `RenderOutput.diagnostics` holds `WrapDiagnostic` values with `page_index()`, `path()`, `reason()` and `message()`.
- **Tree rules (IR v0, update of round 2):** `Text` and `Cell` contain strings, numbers and `PageNumber`, `TotalPages` and `Marker`; anywhere else these placeholders fail with `INVALID_DOCUMENT` and the JSX source.

#### Data-driven tables (Phase 2 round 2)

Implementation details settled in Phase 2 round 2 (`web/src/components`, `web/src/engine/channel.ts`; Rust `channel`, `decode`, `style/document/table.rs`, `layout/tree/table.rs`):

- **API:** `<Table data={rows} columns={columns} />` and `table({ data, columns, … })`. A column is `{ key, header?, width?, align?, className?, sum?, format? }`, typed with `satisfies TableColumn<Row>[]`: `key` must be a property of `Row` whose values a cell can show (`string`, `number`, `bigint`, `null`, `undefined`; a `Date` key is a type error), and `sum`/`format` are only allowed on number properties. Columns with `format` or `sum: true` are **number columns**: their values are integers in minor units (cents) within `±Number.MAX_SAFE_INTEGER`, written with the format; `null` and `undefined` leave the cell empty. All other columns show text: strings as they are, numbers and bigints with `String()`. Anything else (objects, dates) fails with `INVALID_DOCUMENT` at `….data[row].key`, with the JSX source of the table.
- **Table props:** the element-table props (`cellClassName`, `repeatHeader`, `repeatFooter`, `runningTotals`, `className`, …) plus `rowClassName` (every body row; `first:`, `last:`, `odd:` and `even:` count the body rows, so `odd:bg-gray-50` stripes from the first row), `headerClassName` (the header row built from the columns' `header`s; there is no header row when no column has one) and `totals: { label?, className? }` (`footer` until 02.12.2026), a totals row with `label` over the columns before the first `sum` column and the grand total of every `sum` column. A column's `className` applies to its body cells after `cellClassName`; `align` applies to all of its cells, header and footer included. A data table has no children (`INVALID_DOCUMENT`); element rows next to data rows and custom cell components are follow-ups.
- **Totals and running totals:** `runningTotals` works as for element tables, with the running sums of the number cells. The totals row appears once, after the last row, in the table's footer section: `repeatFooter` defaults to `false` for data tables, because the totals row shows the grand total (with `repeatFooter` it shows it on every page).
- **Layout:** a data table is laid out and paginated exactly like the element table with the same rows and cells (a property test compares the page fragments of random tables, and a TS test the PDF bytes). Empty cells have no line box, like empty HTML cells. IR paths address body rows like element rows (`….children[row].children[column]`); the header row is `….columns`, the totals row `….totals`. Where a data table breaks, `renderDetailed()` reports `DOES_NOT_FIT` at the first row of the next page (`….children[row]`), as for element tables. Data tables work in page headers and footers like element tables; placeholders (`PageNumber`, …) and markers are not available in their cells. Class warnings point at the column (`….columns[i]`) or `….rowClassName` and are reported once per table, not once per row.
- **IR v0:** table `{ t: 'table', rows, rowClassName?, headerClassName?, totals?, columns: [{ key?, header?, className?, text?: { at, len }, values?: { at, len }, width?, align?, sum?, format? }], … }` and document `channel: { text?, ends?, values? }` (asset indices). `rows` makes it a data table; a column holds `text` or `values`, `len` must equal `rows`, and the ranges must lie within the channel buffers (`INVALID_DOCUMENT` at `….columns[i].text`). `sum` and `format` need `values`; the data fields on element tables, `totals` without a `sum` column and children on a data table are `INVALID_DOCUMENT`. Rows and cells count against `maxNodes` before anything is allocated for them (`LIMIT_EXCEEDED` at `….rows`), and the channel's buffers against `maxAssetBytes`. The channel format is in [04 – Architecture](04-architecture.md#d-06--bindings-and-boundary-transfer).

### React components

```tsx
// Normal React file: no pragma, the project's existing tsconfig/Vite setup.
import { createContext, use, useContext } from 'react'
import {
    Document,
    Page,
    View,
    Text,
    Table,
    renderToPdf,
} from '@rentnerkev/pdf/react'
import { cn } from '@/lib/cn' // clsx + tailwind-merge

const BrandContext = createContext({ accent: 'text-brand' })

function Heading({
    children,
    className,
}: {
    children: React.ReactNode
    className?: string
}) {
    const brand = useContext(BrandContext)
    return (
        <Text
            role="h1"
            className={cn('text-2xl font-bold', brand.accent, className)}
        >
            {children}
        </Text>
    )
}

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // Suspense-based data loading works
    return (
        <Document title={`Invoice ${data.number}`} lang="de-DE">
            <Page size="A4" className="px-[20mm] py-[15mm]">
                <Heading className={data.overdue ? 'text-red-600' : undefined}>
                    Invoice
                </Heading>
                <Table
                    data={data.items}
                    columns={invoiceColumns}
                    repeatHeader
                />
            </Page>
        </Document>
    )
}

const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, { engine })
```

Implementation details settled in Phase 3 round 1 (`web/src/react`, `web/src/react.ts`; Rust `markup`):

- **Entry point:** `@rentnerkev/pdf/react` exports the components `Document`, `Page`, `View`, `Text`, `Image`, `Svg`, `Link`, `Anchor`, `PageBreak`, `Keep`, `Table`, `Row`, `Cell`, `PageNumber`, `TotalPages` and `Marker`, `renderToPdf(element, { engine?, signal?, timeoutMs? })`, `renderToPdfDetailed()` (page count, warnings, wrap diagnostics) and the shared prop types. Their props are the own runtime's props with `ReactNode` as node type; a type test (`web/src/tests/types/react.tsx`) asserts that every component's props equal `…Props<ReactNode>` and that the non-node props of both paths are identical. `react` and `react-dom` (`^19.0.0`) are optional peer dependencies; the main package keeps zero dependencies. Without `engine`, `renderToPdf` uses the engine `render()` creates on first use. The markup goes to the same engine instance as IR input, so the engine's theme (`createEngine({ theme })`, D-22), fonts, `strict` mode and caches apply to React renders unchanged; the parity test renders the corpus, including its themed document, with the corpus theme through both paths.
- **Rendering:** a namespace import of `react-dom/static` with feature detection: `prerender` where it exists (React 19.2+ on Node.js, every edge and browser build), else `prerenderToNodeStream` (React 19.0 and 19.1 on Node.js). The prelude is collected as UTF-8 bytes and handed to Rust as they are. Every error React reports fails the render with that error, including errors inside `<Suspense>` that server rendering would hide behind the fallback and React 19.3's `browser()` bailouts; the error gets React's `componentStack`. A render React postponed fails with `INCOMPLETE_RENDER`. `timeoutMs` uses a ref'd timer (a `use()` promise that never settles fails the render instead of letting Node.js exit), `signal` aborts the React render; both reject with `RentnerPdfError` code `ABORTED` (the signal's reason as `cause`). Since Phase 4 round 1 they cover the whole call: the same signal cancels the engine's work after React has finished.
- **Markup dialect:** every component renders one `rpdf-*` custom element (`rpdf-document`, `rpdf-page`, `rpdf-slot`, `rpdf-view`, `rpdf-text`, `rpdf-image`, `rpdf-svg`, `rpdf-table`, `rpdf-row`, `rpdf-cell`, `rpdf-page-number`, `rpdf-total-pages`, `rpdf-marker`) with `React.createElement`, so the app's `JSX.IntrinsicElements` stay untouched. `Link`, `Anchor`, `PageBreak` and `Keep` are `rpdf-view`s. The components build the IR fields with the factories and serialize them explicitly: names in kebab case (`cellClassName` → `cell-class-name`), `className` through React as `class`, typed `style` as the JSON attribute `style-json` (the IR's numbers are points; React would write them as pixels), booleans as `''` and `'false'`, numbers in decimal, structured values (`columns`, `bookmark`, `markers`, `numbering`, variants) as JSON. `header`, `footer` and the variants' regions render as `<rpdf-slot name="header">`, `name="first.footer"` and so on; an empty variant slot removes the template's region. Development builds of React add a `debug` id per element (its owner stack from `captureOwnerStack()`, React 19.1+).
- **Registry:** each render has a registry, provided by context, for what React cannot put into attributes: image bytes, SVG markup and letterhead PDFs become asset indices (deduplicated by buffer identity and SVG string, like the IR encoder), and a data table's `data` goes into the columnar channel (D-06), cached per rows array and column, so a component that React renders again after it suspended writes its rows once. The markup keeps the row count and the cell ranges; 1,000 data rows add about 1 KiB of markup.
- **Engine side:** the Rust `markup` module parses the dialect with a strict vocabulary (unknown elements and attributes are `INVALID_DOCUMENT`), tolerant comment handling (React's `<!-- -->` text separators and completed Suspense markers are ignored) and `INCOMPLETE_RENDER` for the error and pending boundary markers `<!--$!-->` and `<!--$?-->`. It applies the own runtime's tree rules (whitespace between boxes, text only in `Text` and `Cell`, a cell's text as one text node, several header nodes in a view) and then the same validation as the JSON path, so both produce the same IR: the scenario parity test renders an invoice written once for both paths (`web/src/tests/react/scenarios`) and every corpus document through React and requires byte-identical PDFs; the WebAssembly parity test renders the React invoice on both backends. The markup counts against `maxInputBytes`, elements against `maxNodes` and nesting against `maxDepth` while parsing.
- **Errors:** errors of the engine with an IR path get the owner stack of the deepest element along that path as `componentStack` in React development builds (the bindings map `debug` ids back to IR paths on demand). Production builds carry no `debug` ids and no stacks for engine errors; errors thrown during the React render always carry React's component stack.
- **Data loading and `NODE_ENV`:** load data with `use()` (inside or outside `<Suspense>`), not with `async` components: React documents `async` components for Server Components only, although `react-dom/static` renders them today. Servers must run React's production build (`NODE_ENV=production`, or a bundle that inlines it): the development build is about five times slower on element-heavy documents (Spike E). Large tables belong in `<Table data columns>`, which keeps React's share small.
- **Mixing paths:** own-runtime components inside a React tree and React components in the own runtime fail with a message that names the right import.

### Factories

```ts
import { document, page, view, text } from '@rentnerkev/pdf'

const doc = document({ title: 'Report' }, [
    page({ size: 'A4' }, [view({ className: 'flex gap-4' }, [text('Hello')])]),
])
```

### Core node set (v1 target)

| Component                            | Purpose                                                                                                 |
| ------------------------------------ | ------------------------------------------------------------------------------------------------------- |
| `Document`                           | Metadata (title, author, subject, keywords, lang, creator, creation date), standards, attachments       |
| `Page` / `Section`                   | Size, orientation, margins, header/footer, template variants (first, odd/even, last)                    |
| `View`                               | Generic box: block, flex or grid container                                                              |
| `Text`, `Span`                       | Paragraphs and inline runs                                                                              |
| `Image`, `Svg`                       | Raster and vector assets (`Image` since Phase 1 step 5b, `Svg` since Phase 2)                           |
| `Table` (+ `Row`, `Cell`)            | Element-based or data-driven tables; multi-page with repeated header/footer rows, spans, running totals |
| `List`                               | Ordered/unordered lists                                                                                 |
| `Link`, `Anchor`                     | External URLs and internal destinations (since Phase 2)                                                 |
| `PageBreak`, `Keep`                  | Explicit breaks, keep-together groups (since Phase 1 step 5b)                                           |
| `PageNumber`, `TotalPages`, `Marker` | Dynamic content evaluated in Rust (D-10, since Phase 2)                                                 |
| `Canvas`                             | Recorded vector drawing commands                                                                        |

## D-08 – Styling: `className` with Tailwind semantics

`tw` is replaced by **`className`**, exactly as in React with Tailwind CSS. Class strings are parsed in Rust following **Tailwind CSS v4 naming and semantics**; typed `style` objects remain available and win over `className` (like inline styles).

| Option                                                                        | Pros                                                                                                                                                   | Cons                                                                |
| ----------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------------------- |
| A. `className` with Tailwind v4 semantics, parsed in Rust, plus typed `style` | Feels like React + Tailwind; works with `clsx`, `cva`, `tailwind-merge` and Tailwind IntelliSense out of the box; zero JS dependencies; cached parsing | We must implement and document a large utility surface              |
| B. Run the real Tailwind compiler in JS and parse generated CSS               | Exact Tailwind behavior                                                                                                                                | Heavy dependency, CSS engine needed in Rust anyway, slow cold start |
| C. Typed style objects only                                                   | Simple                                                                                                                                                 | Not what React/Tailwind developers expect                           |

**Recommendation:** A.

**Decision (30.11.2026):** Accepted with the refinements from [Spike F](spikes/f-classname-tailwind.md), which are part of the semantics below: a documented cascade, a table-driven parser that generates the support matrix and IntelliSense-facing docs, and the shipped `tailwind.css` and `tailwind-merge` config. The maintainer answered the spike's open questions: responsive variants never match, `strict` covers class and value errors only, and the prototype's paper tokens and additive tokens are kept.

Semantics:

- **Units like the browser:** `px` = 1/96 in = 0.75 pt, `rem` = root font size (default 16 px = 12 pt, configurable). Default Tailwind spacing (`p-4` = 1 rem) therefore renders like in a browser at 100 % zoom. Print units are valid everywhere: `w-[42mm]`, `text-[10pt]`, `mt-[1cm]`.
- **Arbitrary values and properties:** `w-[42mm]`, `bg-[#0f766e]`, `grid-cols-[30mm_1fr_auto]`, `text-(--color-brand)` (v4 variable shorthand resolved against theme tokens), and a safe subset of arbitrary properties such as `[orphans:3]`.
- **Modifiers:** opacity (`bg-brand/50`), negative values (`-mt-2`), important (`p-4!`, legacy `!p-4`).
- **Variants with a meaning on paper:** `first:`, `last:`, `odd:`, `even:`, `only:`, `rtl:`, `ltr:`, `print:` (always active). Interactive/screen variants (`hover:`, `focus:`, `dark:`, `group-*`, `peer-*`, `aria-*`, `data-*`) never match; they are ignored with an `IGNORED_VARIANT` warning, so components shared with a web UI still render. Responsive and container variants (`sm:` … `2xl:`, `max-*:`, `@container`) never match either, although a printing browser would evaluate them against the page width: a document's layout must not depend on breakpoints (maintainer decision, 30.11.2026).
- **Print utilities:** Tailwind's own `break-before-page`, `break-after-avoid`, `break-inside-avoid`, `hyphens-auto`, plus RentnerPDF utilities registered for IntelliSense: `keep-with-next`, `widows-*`, `orphans-*`, `repeat-header`.
- **Conflict resolution:** for the same CSS property, the **last class wins**. This matches what `tailwind-merge` produces, so output is identical with or without `twMerge`. The documented cascade: per property last wins, important after normal, variant rules after base rules in Tailwind's variant order, font-size pairs (`text-sm/6`) as in Tailwind v4.
- **Unsupported utilities** (for example shadows with blur, transitions) produce a warning with a suggestion. `strict: true` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and `UNSUPPORTED_CLASS` into errors; `IGNORED_VARIANT` and `NO_EFFECT` stay warnings, so components shared with a web UI also render in strict mode. A support matrix is generated from the parser's own tables, so documentation cannot drift.
- **Performance:** class strings are interned and parsed once per engine (bounded cache keyed by the whole class string); computed styles are memoized per relevant context and shared. Repeated templates (10,000 table rows with the same classes) pay the parse cost once.

Implementation details settled in Phase 1 step 3 (`core/crates/rentnerpdf/src/style`):

- **Typed `style`:** camelCase CSS properties on pages, views and text nodes (`paddingTop`, `fontSize`, `color`, …). Numbers are points; strings are CSS values (`'5mm'`, `'1rem'`, `'calc(100% - 20mm)'`, `'oklch(…)'`, `var(--token)`); unitless properties take numbers (`lineHeight` as a multiplier, `fontWeight`, `opacity`, `flexGrow`, `widows`). Shorthands apply before longhands (`padding`, then `paddingTop`). Like inline styles in CSS, typed properties come after all normal class rules and before `!important` class rules; they set plain properties, so an important `text-sm!` still brings its paired line height. Unknown properties and wrong enum values are `INVALID_DOCUMENT`; invalid string values are `INVALID_VALUE` warnings at `….style.<property>`.
- **Warnings:** each carries `code`, `message`, the node `path` and, for classes, `className` (`class` until 02.12.2026) and an optional `suggestion`. A problem that repeats (the same class on 10,000 rows) is reported once, at its first node. Unknown variants (`foo:`) are `UNKNOWN_CLASS`; Tailwind variants with a paper meaning that are not implemented yet (`nth-*:`, `not-*:`, `*-of-type:`, arbitrary `[&>p]:`) are `UNSUPPORTED_CLASS`. A class token over 512 bytes is `INVALID_VALUE`; a `className` over 16 KiB or 512 classes is a `LIMIT_EXCEEDED` error (`Limits`). `strict` errors use the code `UNSUPPORTED_CLASS` with the warning's text and name the warning's code in `RentnerPdfError.warning` (since 02.12.2026).
- **Cache:** up to 8,192 distinct class strings per engine; further strings are parsed on every use. The built-in theme is built once per process.
- **Root values:** the root font size is 16 px (`createEngine({ rootFontSize })` since Phase 3), the root line height 1.5 (Tailwind's preflight) and the root color black.

Settled in Phase 3 round 1 (coverage and tooling):

- **Support matrix:** [`docs/tailwind-support.md`](../tailwind-support.md) is generated from the utility and variant tables (`bun run support-matrix:update`); `cargo test` fails when it drifts. It also classifies every class Tailwind CSS IntelliSense suggests for Tailwind 4.3.5 plus `tailwind.css` (23,521 classes, committed as `fixtures/classname/tailwind-classes.txt` with the variant list next to it): none is unknown. Each class is **rendered**, **parsed with rendering planned** (accepted without a warning but not yet applied by layout or paint: rounded corners, `opacity-*`, text decoration, white space and word breaking, numeric font variants, text overflow, dashed/dotted/double borders), **unsupported with advice** (`UNSUPPORTED_CLASS`) or **without effect on paper** (`NO_EFFECT`). New: `flex-1/2` fractions (`flex: 50%`), `ordinal`, `slashed-zero`, `diagonal-fractions`, `stacked-fractions`; advice for safe and last-baseline alignment (`items-center-safe`, `items-baseline-last`, …), `content-baseline`, `justify-baseline`, `invisible`, `collapse`, `inline-table`; `visible`, `isolate` and `isolation-auto` have no effect.
- **Drift guards:** `web/src/tests/tailwind` fails when the embedded Tailwind `theme.css`, the class and variant lists or the tailwind-merge fixture differ from the installed `tailwindcss` and `tailwind-merge`; `bun run fixtures:tailwind` regenerates them. `__unstable__loadDesignSystem` is only used there and in `scripts/tailwind`, never at runtime.

Settled in Phase 6b (line breaking; inherited like their CSS properties):

- **Hyphenation:** `hyphens-manual` is the default (CSS initial value): lines break at soft hyphens (U+00AD) and draw a hyphen there. `hyphens-none` removes those breaks too. `hyphens-auto` adds the Knuth–Liang points of the node's language: the nearest `lang` of the text, a view, a table or a cell, else `meta.lang`; the BCP 47 primary subtag picks the patterns. The engine builds its own tries for `de`, `en` (American, also used for `en-GB`), `es`, `fr` and `it` by default. The maintainer kept the Dutch LPPL patterns opt-in on 02.12.2026. The Cargo feature `rentnerpdf/hyphenation-dutch` adds those patterns and is experimental, exempt from SemVer in 1.x until promoted. Words need at least five letters and keep at least two on each side (three after the point in English); a word with a soft hyphen breaks only there. Points inside a ligature or other multi-character cluster and in right-to-left runs are skipped. The hyphen is the U+2010 (else `-`) glyph of the font that set the last letter and extracts as U+00AD, so copy and search give the whole word. `hyphens-auto` without patterns for the language is a `NO_EFFECT` warning at the text. Typed style: `hyphens: 'none' | 'manual' | 'auto'`; arbitrary property `[hyphens:auto]`.
- **Justification:** `text-justify` (`textAlign: 'justify'`) stretches the word separators (space, no-break space) of every line equally to the line width, except the last line and lines before a `\n`; letters are never spaced apart, and a line without separators stays start-aligned. It combines with hyphenation, links and table cells; line breaks stay those of the wrap style.
- **Wrap styles:** greedy breaking stays the default. `text-pretty` (`textWrapStyle: 'pretty'`) selects a total-fit Knuth–Plass breaker (demerits for loose lines, hyphens, consecutive hyphens and a short last line; ragged and justified variants); `text-balance` (`textWrapStyle: 'balance'`) keeps the greedy line count at the narrowest width, for headings. `text-wrap` and `text-nowrap` reset the style to greedy, like Tailwind's `text-wrap` shorthand and tailwind-merge. Documents without these classes render byte-identically to before.
- **Rust API:** `ParagraphStyle::hyphens` (`Hyphens`), `ParagraphStyle::text_wrap_style` (`TextWrapStyle`), `TextAlign::Justify`, `Line::is_hyphenated`, `Line::word_spacing` and `Cluster::is_hyphenation_point`.

Tooling compatibility (verified against current docs on 30.11.2026; IntelliSense re-verified on 01.12.2026 with `bun run intellisense:check`, see [IntelliSense setup](#intellisense-setup)):

| Tool                           | How it works with RentnerPDF                                                                                                                                                                                                                                                                                                                                                                                                                                                       |
| ------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| **Tailwind CSS IntelliSense**  | `className` is in the extension's default `classAttributes`. The extension needs an installed `tailwindcss` package and a CSS entry file with `@import "tailwindcss"`. React+Tailwind projects already have both: add `@import "@rentnerkev/pdf/tailwind.css"` (like the sibling packages). Node/Bun-only projects add `tailwindcss` as a dev dependency and a small `pdf.css` used only by the editor; `tailwindCSS.experimental.configFile` points to it if auto-detection fails |
| **clsx / cn / cva**            | They return strings, so they just work. IntelliSense inside those calls uses the extension's `tailwindCSS.classFunctions` setting                                                                                                                                                                                                                                                                                                                                                  |
| **tailwind-merge**             | v3 supports Tailwind v4.0–4.3; custom colors in `--color-*` need no configuration. RentnerPDF exports a plain config object (`@rentnerkev/pdf/tailwind-merge`) for `extendTailwindMerge` that registers the print utilities – no dependency on tailwind-merge in our package                                                                                                                                                                                                       |
| **Prettier/Bun class sorting** | Order does not change our semantics beyond "last wins" for conflicts, same as with `twMerge`                                                                                                                                                                                                                                                                                                                                                                                       |

`@rentnerkev/pdf/tailwind.css` contains additive `@theme default` tokens only (`--color-paper`, `--color-ink`, `--spacing-page`, which give `bg-paper`, `text-ink` and `p-page`), value keys for `widows-*`/`orphans-*`, and `@utility` stubs that give browsers the closest CSS (`keep-with-next` → `break-after: avoid`, `repeat-header` → `display: table-header-group`, `widows-*`/`orphans-*` → `widows`/`orphans`). It never redefines Tailwind's or the app's tokens (tested against Tailwind's `theme.css`). It exists for editors and theme sharing; no Tailwind build step is ever needed to render PDFs, and the engine compiles the same file into its default theme. Its source is `core/crates/rentnerpdf/assets/theme/tailwind.css`; the build copies it to `dist/tailwind.css`.

`@rentnerkev/pdf/tailwind-merge` exports `rentnerPdfMergeConfig` (plain data and validator functions, no tailwind-merge import), `isLineCount` and the `RentnerPdfClassGroupId` type: `extendTailwindMerge<RentnerPdfClassGroupId>(rentnerPdfMergeConfig)` dedupes `widows-*`, `orphans-*`, `repeat-header` and `keep-with-next` against `break-after-*`. The fixture `fixtures/classname/tailwind-merge.json` (tailwind-merge 3.7.1, 54 class lists) keeps the Rust cascade and `twMerge` in agreement.

### IntelliSense setup

Verified on 01.12.2026 by driving `@tailwindcss/language-server` 0.16.0 (the server inside the VS Code extension) with `bun run intellisense:check`, in temporary projects that are deleted afterwards:

| Scenario                                                                                                                                                     | Setup                                             | First completion | Suggestions                                   | Checked                                                                                                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------ | ------------------------------------------------- | ---------------- | --------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| (a) Bun-only service: `tailwindcss` 4.3.5 dev dependency, editor-only `pdf.css` with both imports and an app `@theme` token, own JSX runtime                 | 0.2 s (cached install)                            | 3.4–3.8 s        | 23,918                                        | Completion in `className`, inside `cn('…')` and in `rowClassName`: `keep-with-next`, `repeat-header`, `widows-2`, `orphans-3`, `break-inside-avoid`, `bg-paper`, `text-ink`, `p-page`, `w-full`, `text-red-600`, `bg-gray-50`; hover `.keep-with-next { break-after: avoid; }` and `.widows-2 { widows: 2; }`; no diagnostics |
| (b) Copy of TanstackDummy (`f681dbd9`, TanStack Start 1.169, Tailwind 4.3.5) with one added `@import '@rentnerkev/pdf/tailwind.css'` in `web/src/styles.css` | 9.5–14.8 s (shallow clone and full `bun install`) | 3.4–3.6 s        | 26,090 (with the sibling packages' utilities) | Same as (a)                                                                                                                                                                                                                                                                                                                   |

Windows 11, Intel Core i7-1255U; other builds ran in parallel, so the times vary.

- **React/Tailwind projects** (TanStack Start, Next.js, Vite): add `@import '@rentnerkev/pdf/tailwind.css';` after `@import 'tailwindcss';` in the existing CSS entry. Nothing else; auto-detection finds the entry.
- **Bun/Node services without a web frontend:** `bun add -d tailwindcss` and an editor-only `pdf.css` with `@import 'tailwindcss'; @import '@rentnerkev/pdf/tailwind.css';` plus the app's `@theme` tokens. No build step reads it; `themeFromCssFile('pdf.css')` shares its tokens with the engine. If the extension does not find it, point `tailwindCSS.experimental.configFile` to it.
- **`cn()`/`clsx()`/`twMerge()`:** `className` is in the extension's default `tailwindCSS.classAttributes`; for class strings inside helper calls add `"tailwindCSS.classFunctions": ["cn", "clsx", "twMerge"]` to the workspace settings (`.vscode/settings.json`). Props such as `rowClassName` need an entry in `tailwindCSS.classAttributes` (`["class", "className", "rowClassName", "headerClassName"]`).
- **Startup:** the language server indexes the workspace once after it starts; until then completion is empty (measured: 3.4–3.8 s for the first completion). This is the same in every Tailwind project.

## D-22 – Themes and design tokens

| Option                                                                                                       | Pros                                                    | Cons                                                                     |
| ------------------------------------------------------------------------------------------------------------ | ------------------------------------------------------- | ------------------------------------------------------------------------ |
| A. JS theme object only (`createEngine({ theme })`)                                                          | Simple, typed                                           | Duplicates tokens that already live in the app's Tailwind CSS            |
| B. Tailwind v4 CSS `@theme` as the source of truth, read by RentnerPDF (`themeFromCss()`), plus JS overrides | One token source for the web app, IntelliSense and PDFs | Needs a small CSS parser for `@theme` blocks and CSS color/length values |
| C. Require the Tailwind compiler to resolve the theme                                                        | Exact                                                   | Heavy dependency                                                         |

**Recommendation:** B with A as override layer:

1. Built-in default: Tailwind v4's `theme.css` embedded unchanged (MIT notice in the third-party notices), plus RentnerPDF's `tailwind.css` and engine-only paper values for the shared `--rentner-*` tokens.
2. `themeFromCss(cssText, { scopes })` (and `themeFromCssFile(path)` in `@rentnerkev/pdf/node`, following relative `@import`s and package imports of `@rentnerkev/*` theme files): reads `@theme` blocks, `:root` and scope selectors (default `.rentner-pdf`), including `--color-*: initial` resets and the sibling packages' `--rentner-*` semantic tokens.
3. `createEngine({ theme: { … } })` for explicit overrides.

Override order: Tailwind default → `tailwind.css` → paper tokens → app CSS (`@theme`, then `:root`, then the scope selectors) → JS overrides. `:root` tokens beat `@theme` variables of the same name, as unlayered CSS beats `@layer theme` in the browser.

Paper tokens: the sibling packages default to a dark UI (for example `--rentner-surface: #181a1f`), which would print dark boxes on white paper. The engine therefore sets plain custom properties (not `@theme`, so they never reach the web app): `--rentner-surface: #ffffff`, `--rentner-control: #f9fafb`, `--rentner-foreground: #111827`, `--rentner-muted: #6b7280`, `--rentner-border: #e5e7eb`. An app that keeps dark tokens on `:root` gets paper colors in PDFs and can still override them in `.rentner-pdf`.

**Decision (30.11.2026):** Accepted, refined by [Spike F](spikes/f-classname-tailwind.md) as described above; the maintainer agreed to the paper values and the `.rentner-pdf` default scope.

Built-in default since Phase 1 step 3: `theme.css` of Tailwind v4.3.5 (embedded unchanged, notice in `THIRD_PARTY_NOTICES.md`), the additive tokens `--color-paper`, `--color-ink` and `--spacing-page: 20mm`, and the paper values above. Since Phase 3 round 1 the additive tokens come from the shipped `tailwind.css`, and app themes are read (the clipping option follows).

Implementation details settled in Phase 3 round 1:

```ts
import { createEngine, themeFromCss } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

const engine = await createEngine({
    theme: [
        await themeFromCssFile('src/styles.css'), // follows ./ and @rentnerkev/* imports
        themeFromCss(pdfCss, { scopes: ['.rentner-pdf', '.invoice'] }),
        { '--color-brand': '#0f766e' }, // JS overrides, applied last
    ],
    rootFontSize: 16,
})
engine.themeWarnings // INVALID_THEME warnings; [] for a sound theme
```

- **`themeFromCss(css, { scopes, source })`** returns plain, frozen data (`{ stylesheets, warnings }`); the Rust engine reads the CSS when the engine is created, so native and WebAssembly behave the same. `scopes` defaults to `['.rentner-pdf']` (`DEFAULT_THEME_SCOPES`); `[]` reads `@theme` and `:root` only; selectors compare with collapsed whitespace, and a rule whose selector list contains a scope counts as scope. `source` names the CSS in warnings. Imports are not followed; relative and `@rentnerkev/*` imports produce a warning that points to `themeFromCssFile()`.
- **What the reader takes:** `@theme` blocks at the top level with any options (`default`, `inline`, `reference`, `static`); custom properties on `:root`, `html`, `:host` and the scopes; the same inside `@layer` blocks and `@media` blocks whose query list contains `print` or `all` (up to 16 levels); `!important` is dropped. Everything else (`@utility`, `@keyframes`, `@supports`, other `@media`, style rules, nested rules) is skipped. Like Tailwind, a `@theme default` declaration never replaces a value a non-default `@theme` declaration set; `--name: initial` removes a variable; `--namespace-*: initial` removes a namespace (keeping `--font-weight-*` for `--font-*`, `--text-shadow-*` for `--text-*` and Tailwind's other exceptions); `--*: initial` removes every theme variable, also those of `tailwind.css` (paper tokens stay, they are no theme variables). `var()` and `--theme()` resolve with fallbacks, up to 32 levels.
- **Override order, as resolved:** JS overrides → scope tokens → `:root` tokens → `@theme` variables (built-in, then app, in source order) → paper tokens. Only `@theme` variables and JS overrides define utilities (`--color-brand` → `bg-brand`); `:root` and scope tokens change the value of a theme variable of the same name and feed `var()`, as in the browser. JS overrides follow `@theme` rules (`'initial'`, `'--color-*': 'initial'`); every stylesheet applies before every override, whatever the list order in `createEngine({ theme })`.
- **Garbage never fails:** malformed CSS, invalid token values (`--color-brand: nope`), undefined variables without fallback, cycles, unusable scopes, non-custom-property overrides, an invalid `rootFontSize` (1–1000 px) and exceeded limits become `INVALID_THEME` warnings in `engine.themeWarnings` (Rust: `Engine::theme_warnings()`), with the stylesheet's `source` (or `theme.stylesheets[<index>]`), `theme.variables` or `rootFontSize` as path. `strict` does not turn them into errors. Limits: 4 MiB and 50,000 custom properties per stylesheet, 256 stylesheets, 10,000 overrides, 32 scopes of at most 256 bytes.
- **`themeFromCssFile(path, { scopes, root })`** (`@rentnerkev/pdf/node`) reads the file and, depth-first before it, what it imports: relative `.css` imports inside `root` (default: the entry's directory; symlinks resolved), and `.css` files of `@rentnerkev/*` packages, resolved like Node from the importing file and confined to their package. `tailwindcss` and `@rentnerkev/pdf/tailwind.css` are built in; other packages and URLs are never read; absolute paths and `file:` URLs are refused with a warning; imports with a media query apply only for `print`/`all`. Each file is read once (cycles are cut with a warning); at most 64 files, 16 levels of imports, 4 MiB per file and 16 MiB in all ([07 – Security](07-security.md)). A missing entry file throws; everything else is a warning in `theme.warnings`.
- **Bindings:** `NativeEngine(fonts, defaultFonts, { strict, imageCacheBytes, theme: { stylesheets, variables, rootFontSize } })` and `themeWarnings()`; WebAssembly `EngineOptions.addThemeStylesheet(css, scopes, source)`, `addThemeVariable(name, value)`, `rootFontSize` and `Engine.themeWarnings()`. Engines without a theme share the process-wide built-in theme; a themed engine builds its own once, when it is created (0.6–1.0 ms with TanstackDummy's `styles.css` and RentnerTable's `theme.css`, native release build).

Color handling: Tailwind v4's default palette uses `oklch()`. The engine parses hex, `rgb()`, `hsl()`, `oklch()`, `oklab()` and simple `color-mix()` with its own CSS Color 4 code (no color crate in shipped code), converts to sRGB with CSS gamut mapping by default (clipping as an option), and supports alpha (transparency is forbidden in PDF/A-1; PDF/A-2+ allows it, and the validator reports conflicts). CMYK output is out of scope for 1.0.

## D-09 – React integration

The maintainer asked for a comparison of a full React integration (hooks, context) with the simple adapter. Four options:

|               | A. Own JSX runtime                                        | B. Element walker (Satori-style)                         | C. Custom reconciler (`react-reconciler`)                                                                                                                                                  | D. Static React rendering (`react-dom/static`)                                                                                                                                                       |
| ------------- | --------------------------------------------------------- | -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| How           | Own `jsx()` builds lazy elements, evaluated in `render()` | Walk React elements, call function components directly   | Host config builds IR nodes; React runs a real render                                                                                                                                      | React renders our components to a restricted custom-element markup (`<rpdf-view class="…">`) via `prerender`/`prerenderToNodeStream`; Rust parses it                                                 |
| Hooks         | Own `useContext` only                                     | None (calling hooks outside React throws)                | All                                                                                                                                                                                        | All (state = initial state; effects never run, which suits documents)                                                                                                                                |
| Context       | Own lightweight context                                   | No                                                       | Yes                                                                                                                                                                                        | Yes                                                                                                                                                                                                  |
| Async data    | `async` components                                        | No                                                       | Suspense possible, needs custom waiting logic                                                                                                                                              | `use()` + Suspense; `prerender` waits for all data                                                                                                                                                   |
| Dependencies  | None                                                      | `react` (types/element shape)                            | `react` + `react-reconciler` pinned to the exact React minor                                                                                                                               | App's `react` + `react-dom` (already present in React apps)                                                                                                                                          |
| Compatibility | Ours                                                      | Element `$$typeof` changed in React 19; otherwise stable | `react-reconciler` is officially experimental; versions are tied to React minors (React 19.2 changed `createContainer`'s parameters); mismatch errors are a known pain in custom renderers | Public, stable React 19 API; works across 19.x minors; Web Streams (Bun, browser, edge) and Node streams                                                                                             |
| Performance   | Fastest (no framework overhead)                           | Fast                                                     | Fiber per element, retained fiber tree                                                                                                                                                     | React's optimized server renderer + fast Rust parsing of a tiny markup dialect; overhead to measure                                                                                                  |
| Constraints   | Not React                                                 | Not React                                                | Maintenance burden                                                                                                                                                                         | Non-primitive props are omitted by React's SSR for custom elements, so our components serialize props explicitly; binary assets go through a per-render registry (via context), never through markup |

**Recommendation:** **A + D.** Keep the own JSX runtime as the zero-dependency, maximum-performance path, and make D the React integration: real hooks, context, `use()`/Suspense and the app's existing React setup, using only stable public React APIs. B is dropped (D covers React projects fully; A covers projects without React). C is rejected because of the `react-reconciler` version coupling, unless Spike E shows that D's markup round trip is not viable.

**Decision (30.11.2026):** Accepted: **A + D**. [Spike E](spikes/e-react-integration.md) produced byte-identical IR from both paths, with hooks, context, `use()` and Suspense working on React 19.0.0 and 19.3.1 under Node.js and Bun; the overhead is sub-millisecond for an invoice and bounded for large documents when tables use `data`/`columns`. Implementation guidance for Phase 3: `renderToPdf()` with feature detection (`prerender`, else `prerenderToNodeStream`), explicit prop serialization with a per-render registry, a Rust `markup` module with a strict vocabulary and a fuzz target, shared prop types with a parity test, and a CI matrix from the oldest supported 19.x to React's `canary` channel.

### Data-driven tables: keeping DX and performance together

Rendering 10,000 rows as 60,000 React elements costs time in any React-based approach. `Table` therefore also accepts `data` + `columns` in both JSX paths:

```tsx
const invoiceColumns = [
    { key: 'name', header: 'Item', width: '1fr' },
    { key: 'qty', header: 'Qty', width: '15mm', align: 'right' },
    { key: 'amountCents', header: 'Amount', width: '30mm', align: 'right', format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }, sum: true },
] satisfies TableColumn<Item>[]

<Table data={items} columns={invoiceColumns} repeatHeader runningTotals={{ carryForwardLabel: 'Carried forward', broughtForwardLabel: 'Brought forward' }} totals={{ label: 'Total' }} className="text-sm" rowClassName="odd:bg-gray-50" />
```

Rows travel as compact data (see D-06), cells are rendered natively in Rust, and custom cell components remain possible for columns that need them. This keeps the React API natural while large business documents stay fast. Implemented in Phase 2 round 2 for the own runtime and the factories; see [the implementation details](#data-driven-tables-phase-2-round-2). Custom cell components are a follow-up.

## D-10 – Dynamic page content

Placeholder nodes evaluated in Rust (`PageNumber`, `TotalPages`, `Marker` like CSS `string-set`) plus page template variants (first/odd/even/last). No per-page JS callbacks (they would cross the boundary per page and break parallelism). Running subtotals and carried-forward rows use the same mechanism with integer minor units supplied by the caller (no floating-point money); formatting in Rust is a small pattern formatter, not a locale database. A two-pass JS callback mode can be added later if real cases need it.

## Engine API

```ts
type FontSource = Uint8Array | ArrayBuffer // TrueType/OpenType bytes, like ImageSource

interface EngineOptions {
    fonts?: FontSource[]
    defaultFont?: boolean // the bundled Noto Sans family, default true
    theme?: ThemeInput // themeFromCss() / themeFromCssFile() results, JS overrides, or a list of both
    rootFontSize?: number // px, default 16
    strict?: boolean // warnings become errors, except IGNORED_VARIANT and NO_EFFECT
    threads?: number | 'auto' // native only; 1 to 1024, default one per core
    cache?: { shapedRunsMax?: number; imageBytesMax?: number } // 0 disables; defaults 16,384 runs, 64 MiB
    limits?: Limits | 'unlimited' // see 07 – Security
    backend?: 'auto' | 'native' | 'wasm'
    wasmModule?: Uint8Array | ArrayBuffer | URL | string | WebAssembly.Module // WASM backend, see step 5b
}

type RenderInput = PdfElement | DocumentInput // elements are evaluated to the IR first

interface Engine extends Disposable, AsyncDisposable {
    readonly backend: 'native' | 'wasm'
    readonly themeWarnings: readonly RenderWarning[] // INVALID_THEME, Phase 3
    readonly threads: number // Phase 4; 1 on WASM
    render(doc: RenderInput, options?: RenderOptions): Promise<PdfBytes> // Uint8Array<ArrayBuffer>
    renderDetailed(
        doc: RenderInput,
        options?: RenderOptions,
    ): Promise<RenderResult> // pdf, pageCount, warnings (Phase 1), wrap diagnostics (Phase 2); timings later
    renderToStream(
        doc: RenderInput,
        options?: RenderOptions,
    ): ReadableStream<Uint8Array<ArrayBuffer>>
    renderMany(
        docs: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        options: BatchOptions & { stopOnError: true },
    ): AsyncIterable<BatchRendered>
    renderMany(
        docs: Iterable<RenderInput> | AsyncIterable<RenderInput>,
        options?: BatchOptions,
    ): AsyncIterable<BatchResult> // in input order
    renderSync(doc: RenderInput, options?: RenderOptions): PdfBytes // for scripts/CLIs; synchronous components only
    stats(): EngineStats // Phase 4: cache numbers, renders active and queued
    registerFont(font: FontSource): Promise<void> // Phase 7a, see "Engine lifecycle"
    close(): Promise<void> // Phase 7a; [Symbol.dispose]() and [Symbol.asyncDispose]() call it
}

interface BatchOptions {
    signal?: AbortSignal // cancels the batch and the documents in progress
    concurrency?: number // documents in progress or waiting to be read; default 2 × threads (native), 1 (WASM)
    stopOnError?: boolean // default false: a failed document yields { ok: false } and the batch goes on
}

type BatchResult =
    | (RenderResult & { index: number; ok: true }) // BatchRendered
    | { index: number; ok: false; error: unknown } // BatchFailed

interface RenderOptions {
    signal?: AbortSignal // Phase 4: rejects at once with ABORTED, the engine stops at its next page or paragraph
    compression?: 'fast' | 'balanced' | 'small' // krilla currently has a fixed level; needs an upstream option
    // Standards and attachments are Document props since Phase 5 (see below);
    // output is always deterministic, so `deterministic` was dropped.
}

// React path (from @rentnerkev/pdf/react); Phase 3 round 1 implements
// `engine`, `signal` and `timeoutMs` of these options.
declare function renderToPdf(
    element: React.ReactNode,
    options?: RenderOptions & { engine?: Engine; timeoutMs?: number },
): Promise<PdfBytes>
declare function renderToPdfDetailed(
    element: React.ReactNode,
    options?: RenderOptions & { engine?: Engine; timeoutMs?: number },
): Promise<RenderResult>

// Convenience for scripts: lazily creates and reuses a default engine.
declare function render(
    doc: RenderInput,
    options?: RenderOptions,
): Promise<PdfBytes>
```

Settled in Phase 4 round 1 (01.12.2026; architecture in [04](04-architecture.md#concurrency-model), limits in [07](07-security.md#d-14--resource-limits)):

- **Implemented now:** `threads`, `cache.shapedRunsMax`, `limits`, `engine.threads`, `stats()`, `renderMany`, `renderToStream` and `signal` in `RenderOptions` on both backends. Phase 5 moved `standard` and `attachments` to the `Document` (they describe the document, travel in the IR and work on every path, including React and `renderMany`) and dropped `deterministic` (the engine never reads the clock, so every render is deterministic). `compression` waits for an upstream krilla option; `registerFont` and disposal landed in Phase 7a ([engine lifecycle](#engine-lifecycle-phase-7a)). WebAssembly accepts `threads` and keeps one.
- **Inputs:** `renderMany` and `renderToStream` take every `RenderInput` (JSX elements are evaluated per document) rather than only `DocumentInput`.
- **Batch results:** the plan's `AsyncIterable<RenderResult>` became `AsyncIterable<BatchResult>`: per-document errors must not end the batch, so a result is either a `RenderResult` with `index` and `ok: true`, or `{ index, ok: false, error }`. With `stopOnError: true` the first error is thrown instead, and an overload narrows the items to `BatchRendered`. The input is read only when a slot is free (an `AsyncIterable` from a database cursor works), results come in input order, and a `break`, an error or the batch `signal` cancels the documents in progress before the iteration returns.
- **Signals:** a signal that aborts rejects the promise at once with `ABORTED` (the reason as `cause`) and cancels the native render through a cancel token; a render waiting for a thread stops when it starts. `renderSync` and WebAssembly renders block their thread, so a signal only stops them before they start. Time limits are `AbortSignal.timeout(ms)`; the React path keeps its `timeoutMs`, which now covers the engine as well.
- **Streams:** chunks of 64 KiB of the finished PDF, `ReadableStream<Uint8Array<ArrayBuffer>>` so `new Response(stream)` type-checks like `PdfBytes`. The render starts when the stream is created; cancelling the stream cancels it. Incremental output while pages are written is post-1.0 (krilla buffers the document, D-11).
- **Validation:** `threads` (integer 1–1024 or `'auto'`), cache sizes (integers 0 to 2³² − 1) and limits (known names, non-negative safe integers or `Infinity`) are checked by `createEngine` before an engine exists: `RangeError` for values, `TypeError` for unknown limit names.

### Engine lifecycle (Phase 7a)

Decided 01.12.2026 for `createEngine()` engines on both backends and for `createWorkerEngine()` (roadmap Phases 4/5 moved `registerFont` and `Disposable` here):

- **`registerFont(font: FontSource): Promise<void>`** on every engine. Fonts are `Uint8Array` or `ArrayBuffer` (`FontSource`, also for `EngineOptions.fonts`; anything else is a `TypeError`). A render uses the fonts the engine has when its document reaches the engine (after its components are evaluated): native and WebAssembly register before the call returns, the worker engine queues the registration with the renders. Renders already in the engine keep their fonts, so a registration never changes their bytes, and documents that do not use the new font render byte-identically afterwards (tested). Semantics as for `EngineOptions.fonts`, except that the **default family never changes**: it is the family of the engine's first font (`fonts[0]`, else the bundled Noto Sans, else the first registered font); a new family comes last in the fallback chain, a font of a family registered before adds a face, and a family the bundled fonts define is replaced by the new one. `UNSUPPORTED_FONT` and `LIMIT_EXCEEDED` (`limits.maxFontBytes`) reject and leave the fonts unchanged. The promise exists for the worker engine and keeps the three engines alike; errors are rejections everywhere.
- **Rust:** the font registry is copy on write. `Engine::register_font(&self)` parses into a clone of the current `FontSet` (the parsed faces are shared) under a registration lock and swaps it in behind an `RwLock`; a render takes the current set when it starts, and `RenderInput::with_fonts(engine.fonts())` pins it earlier: the Node-API binding takes the set when a render is called, so a render queued for a thread is unaffected by a later registration. Font ids only grow, so the shaped-run cache stays valid; converted SVGs (their text is shaped while converting) are cached per font generation, and a render with an older set never stores its SVGs. A set of another engine is refused with `INVALID_DOCUMENT`.
- **`close(): Promise<void>`**, one name for every engine (the worker engine's `terminate()` is renamed): from the call on, renders, batches, streams, React renders, `registerFont` and `stats` fail with the new code **`ENGINE_CLOSED`** (`renderSync` and `stats` throw it). Renders in progress — evaluating components, queued or rendering — are **cancelled, not awaited**: they reject with `ABORTED` whose `cause` is an `ENGINE_CLOSED` error; native renders stop at their next page or paragraph through their cancel tokens, and a batch in progress throws `ABORTED`. The promise resolves once the backend's work has stopped and the engine is released: the Node-API handle is dropped (`NativeEngine.close()`; renders still on the render threads hold their own reference until they end, then caches and threads go), the WebAssembly instance is freed, the worker is terminated (over a `MessagePort` the port is closed and a running render finishes on the other side with its result dropped). Calling `close()` again returns the same promise; `backend`, `threads` and `themeWarnings` keep their values. Cancelling rather than draining keeps `close()` bounded in time and matches what `terminate()` did; renders that must finish are awaited before closing.
- **Disposal:** `[Symbol.asyncDispose]()` is `close()`, `[Symbol.dispose]()` starts it without waiting, so `await using engine = await createEngine()` and `using` work (the keys fall back to `Symbol.for('Symbol.dispose')` where a browser lacks them, as Babel's helpers do). The typings reference `lib.esnext.disposable` (`preserve="true"`), so consumers need no lib setting. A sync `using` block that returns an unawaited render promise cancels it: await renders inside the block.
- **Not changed:** the convenience `render()` keeps its process-wide default engine, which is never closed.

## Standards and attachments (Phase 5)

Settled on 01.12.2026 (PDF/A and ZUGFeRD part of Phase 5; tagged PDF and PDF/UA-1 follow in a parallel branch with the same shape):

```tsx
<Document
    title="Rechnung RE-2026-0042"
    creationDate="2026-12-01T09:30:00+01:00" // required by PDF/A; the engine never reads the clock
    standard="pdf-a-3b" // or 'pdf-a-2b' | 'pdf-a-2u' | 'pdf-a-3u', or a list with at most one per family
    attachments={[
        {
            name: 'factur-x.xml',
            src: xml, // bytes or a string (UTF-8), sent as an asset buffer of its own (D-06)
            mimeType: 'text/xml', // required by PDF/A-3
            description: 'Factur-X invoice', // required by PDF/A-3
            relationship: 'Alternative', // Source | Data | Alternative | Supplement | Unspecified (default)
            modificationDate: '2026-12-01', // opt-in; PDF/A-3 falls back to creationDate
        },
    ]}
    facturX={{ conformanceLevel: 'EN 16931' }} // optional documentFileName, default factur-x.xml
>
```

- **IR:** `Document.standards` (`["pdf-a-3b"]`), `Document.attachments` (`{ asset, name, mimeType?, description?, relationship?, modificationDate? }`) and `Document.facturX` (`{ conformanceLevel, documentFileName? }`). The factories take the same props (`document({ standard, attachments, facturX }, pages)`); the React path serializes them as JSON attributes of `rpdf-document` and puts attachment bytes into its registry. `RenderOptions` keeps `signal` only.
- **Writer:** krilla's validators for PDF/A-2b, 2u, 3b and 3u: the output intent with krilla's sRGB ICC profile (CC0, see `THIRD_PARTY_NOTICES.md`), the `pdfaid` part and conformance in the XMP metadata, ICC-based colors. The metadata (title, author, subject, keywords, language, creator, producer, dates) goes to the info dictionary and XMP as before. Documents without a standard keep their exact bytes.
- **Factur-X / ZUGFeRD 2.1+:** the `fx` namespace (`urn:factur-x:pdfa:CrossIndustryDocument:invoice:1p0#`) with `DocumentType` `INVOICE`, `DocumentFileName`, `Version` `1.0` and `ConformanceLevel`, described by a PDF/A extension schema through krilla's custom XMP schemas, which the pinned revision `e750d27` already has (no krilla bump). It needs PDF/A-3 and an attachment of that name. The engine never creates or parses the invoice XML; ZUGFeRD 1.0/2.0 schemas are not written.
- **Errors, decided per feature** (`STANDARD_VIOLATION` with the IR path, never a file that claims a conformance it lacks): no `creationDate` (`meta.creationDate`); letterheads, since krilla cannot verify another PDF's content (`pages[i].letterhead`, also variants; flattening is a follow-up); attachments in PDF/A-2, which allows only PDF/A files the engine cannot verify (`attachments[0]`); attachments without `mimeType` or `description` in PDF/A-3; and what krilla finds while writing: characters without a glyph (`.notdef`), glyphs without Unicode in the `u` levels, fonts whose license forbids embedding, SVG gradients that need PostScript functions (at the SVG's path), strings beyond the PDF/A limits. Malformed fields are `INVALID_DOCUMENT`: two PDF/A levels, unknown standards or Factur-X levels, `facturX` without PDF/A-3 or without its attachment, attachment names that are empty, repeated, `.` or `..` or contain slashes, colons, control or bidirectional control characters, invalid MIME types or dates, an attachment whose buffer a node uses, and (since Phase 7) a `meta.lang` that is not a BCP 47 tag or metadata text with control characters, which the XMP packet cannot hold.
- **Relationships:** `/AFRelationship` and the catalog's `/AF` array exist in PDF 2.0 and PDF/A-3; krilla writes PDF 1.7 otherwise, so attachments of documents without a PDF/A-3 standard carry name, MIME type, description and date, but no relationship.
- **Determinism:** no date is ever taken from the clock; the same input gives the same bytes with and without standards (Rust tests), and on native and WebAssembly (parity test).
- **Validation:** veraPDF checks the corpus as PDF/A-3b and Mustang checks the ZUGFeRD recipe's invoice in the `Standards` workflow ([08 – Testing](08-testing.md)).

Assets are bytes (`Uint8Array`), never paths or URLs in the core API. `node:fs` helpers live in `@rentnerkev/pdf/node` so browser/edge bundles never touch the file system.

### Browser preview (Phase 4 round 2)

```ts
// @rentnerkev/pdf/worker, on the page
declare function createWorkerEngine(
    options: WorkerEngineOptions,
): Promise<WorkerEngine>
interface WorkerEngineOptions extends Omit<
    EngineOptions,
    'backend' | 'threads'
> {
    worker: RenderWorkerPort // a Worker that runs serveRenderWorker(), or a MessagePort
}
interface WorkerEngine extends Disposable, AsyncDisposable {
    readonly backend: 'wasm'
    readonly themeWarnings: readonly RenderWarning[]
    render(input: RenderInput, options?: RenderOptions): Promise<PdfBytes>
    renderDetailed(
        input: RenderInput,
        options?: RenderOptions,
    ): Promise<RenderResult>
    registerFont(font: FontSource): Promise<void> // Phase 7a: queued with the renders
    close(): Promise<void> // Phase 7a, was terminate(): pending renders ABORTED, later calls ENGINE_CLOSED
}
// @rentnerkev/pdf/worker, in the worker module
declare function serveRenderWorker(port?: RenderWorkerPort): void

// @rentnerkev/pdf/react
declare function usePdf(
    document: RenderInput | null | undefined,
    options: { engine: PdfRendererSource; debounceMs?: number }, // default 200 ms
): { state: UsePdfState } // status, pdf, url, pageCount, warnings, diagnostics, error
declare function PdfPreview(props: PdfPreviewProps): ReactNode // usePdf + <iframe>
```

```tsx
// pdf.worker.ts
import { serveRenderWorker } from '@rentnerkev/pdf/worker'
serveRenderWorker()

// InvoicePreview.tsx
let engine: Promise<WorkerEngine> | undefined
const pdfEngine = () =>
    (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    }))

export function InvoicePreview({ invoice }: { invoice: InvoiceData }) {
    return (
        <PdfPreview
            document={<Invoice invoice={invoice} />}
            engine={pdfEngine}
            className="h-full w-full"
        />
    )
}
```

- **Where it lives:** the worker helper is its own subpath, `@rentnerkev/pdf/worker`, because it is browser-only and framework-free (any UI library can use it), while the main entry stays the server engine and keeps worker code out of server bundles; it imports neither React nor the native loader (tested by bundling it for browsers). `usePdf` and `PdfPreview` live in `@rentnerkev/pdf/react`, next to the components, and use the app's `react` (still an optional peer). In Nitro-based apps (TanStack Start), a client component that previews PDFs needs `rentnerPdf({ client: 'allow' })`, as documents import `@rentnerkev/pdf` or `/react` into the client bundle.
- **Protocol:** components are functions and cannot cross to a worker, so `render` evaluates them on the page and encodes the IR there (the same `prepareEngineOptions`, evaluation and encoder as `createEngine`); the worker receives bytes only and creates its engine from the validated, cloneable options (fonts as bytes, theme, limits, `strict`, caches, `wasmModule` with a `URL` as its string). The IR JSON and the PDF are transferred; the caller's image and font bytes are copied, so a logo reused for every preview stays usable (transferring would detach it). Errors cross in the bindings' format (`CODE: message (at path)`) and become `RentnerPdfError`s on the page, where the JSX source locator of the evaluation lives, so codes, IR paths and JSX sources are the same as with `createEngine`. Messages carry a protocol tag (`rentnerpdf-worker/1`); others are ignored.
- **Cancellation:** the WebAssembly engine renders synchronously and cannot be interrupted without `SharedArrayBuffer` (cross-origin isolation), so the page keeps the queue: one render at a time is in the worker, in call order. An aborted `signal` rejects at once with `ABORTED`; a render that is still waiting is never posted, and a render in the worker finishes there with its result dropped. A worker that fails to load or throws outside a request rejects every pending and later render.
- **`usePdf`:** renders when the document changes in content, not in identity (`sameDocument`: element types by identity, props and IR deeply, bytes by content), so `usePdf(<Invoice invoice={invoice} />, …)` in a component that re-renders does not loop; the document must have stayed unchanged for `debounceMs`, and a newer document aborts the render in progress through its `signal`. It returns only `state`: `status` (`idle`, `rendering`, `done`, `failed`), the latest `pdf` and its object `url` (revoked when replaced and on unmount), `pageCount`, `warnings`, `diagnostics` and the latest `error`; the previous PDF stays while a newer document renders or fails. `engine` is a renderer (any object with `renderDetailed`, so `createEngine()` engines work too), a promise of one, or a function called when a render starts, so server rendering never creates a worker; it must keep its identity. `PdfPreview` shows the URL in an `<iframe>` (a fresh frame per PDF keeps the frame's history empty) and passes other props to it.
- **Playground:** renders with `usePdf` and the worker engine (`lib/render-worker.js`); one Bun build with code splitting gives the app, the worker and the import map's package entries shared modules, so the editor's documents and the app use one `@rentnerkev/pdf` instance and React exists once. A 30,000-row table (732 pages, 1.2 s on WebAssembly) kept the page's longest blocked stretch at about 100 ms (module import and evaluation on the page) instead of the whole render.
- **Not yet:** React-component documents (`@rentnerkev/pdf/react` elements) in the worker engine (they need `react-dom/static` on the page and the owner-stack lookup, which is synchronous on the backend, across the worker boundary); interrupting a render inside the worker; bundler integration of the WebAssembly glue and the default fonts for browser builds (the `browser` conditional exports; until then the worker loads them next to its bundle, `pkg/` and `../fonts/`, as in the playground).

## Tagged PDF and PDF/UA-1 (Phase 5)

Decided 01.12.2026 (`web/src/components`, `web/src/ir`; Rust `tagging.rs`, `layout/structure.rs`, `pdf/tags.rs`):

- **Opt-in:** `<Document tagged>` (IR `tagged: true`) writes a structure tree; `<Document standard="pdf-ua-1">` (IR `standards: ["pdf-ua-1"]`, the list the PDF/A levels share, at most one per family) implies it and adds PDF/UA-1. Without either, nothing changes: no checks, no structure, the same bytes as before.
- **Reading order** is document order (the IR, not paint order): `order`, absolute positioning and the visual order of table sections do not change it, except that header rows come before and footer rows after the body. A node split over pages stays one element.
- **Roles** (`role`, unknown ones are `UNKNOWN_ROLE` warnings and keep the default):

    | Node           | Default                                                                          | Other roles                                                                                                                                                                                                                                                                                                        |
    | -------------- | -------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
    | `Text`         | `P`; directly part of an enclosing cell, heading, caption, label, figure or link | `h1`–`h6` (`H1`–`H6` with the text as title), `caption`, `blockquote`, `code`, `label` (`Lbl` directly in a list item, else `P`), `presentation`/`none` (part of the enclosing element)                                                                                                                            |
    | `View`, `Link` | no element (its children belong to the enclosing one)                            | `section`, `article`, `part`, `div`, `blockquote`; `figure` (`Figure` with `alt`, all content inside is the figure's); `list` (`L`; children that are no items get one); `listitem` (`LI`: labels stay, the rest becomes `LBody`); `p`, `h1`–`h6`, `caption`, `code`, `label` (the view's texts form that element) |
    | `Image`, `Svg` | `Figure` with `alt`                                                              | `artifact`; `alt=""` is decorative too                                                                                                                                                                                                                                                                             |
    | `Table`        | `Table` with `THead`, `TBody`, `TFoot`, `TR`                                     | `presentation`/`none` (a layout table: its cells' content belongs to the enclosing element)                                                                                                                                                                                                                        |
    | `Cell`         | `TH` in header rows, `TD` elsewhere                                              | `th`, `td`; `scope` `col` (default in header rows), `row` (default elsewhere), `both`                                                                                                                                                                                                                              |
    | any            |                                                                                  | `artifact`: the subtree is decoration                                                                                                                                                                                                                                                                              |

- **Alt text:** `alt` on `Image`, `Svg` and figure views (IR `ViewNode.alt` is new). In tagged documents a non-decorative image or figure without it is a `MISSING_ALT_TEXT` warning, an `INVALID_DOCUMENT` error in `strict` mode and a `STANDARD_VIOLATION` in PDF/UA-1 (at the node's path). Images inside a figure view, in headers and footers and in artifacts need none. `alt` on `Text` becomes the paragraph's `Alt`.
- **Tables:** cells span with `RowSpan`/`ColSpan`; every row gets one cell per column (missing ones become empty `TD`s), so the grid stays regular. Header cells carry `Scope`. Data tables tag their generated header row as `TH`s and their footer as `TD`s.
- **Artifacts:** headers and footers with their page numbers (pagination artifacts, subtype `Header`/`Footer`), page backgrounds and letterheads (`Background`), backgrounds and borders of boxes (`Layout`), header and footer rows repeated on later pages (the first occurrence is the content) and running-total rows (`Pagination`), and `role="artifact"` subtrees.
- **Links:** a link box is a `Link` element holding its content and the annotations of all its fragments; annotations get `Contents` from the link's text, else its images' `alt`, else the target. Links in headers, footers and artifacts get `Link` elements with only their annotations, after the content.
- **Language:** `lang` on `View`, `Text`, `Table` and `Cell` becomes `Lang` on the element where it differs from the enclosing one (text directly in a cell gets a `Span`); the document's `lang` goes on the document element and the catalog.
- **PDF/UA-1** (krilla's validator on, PDF 1.7): `title` (shown via `DisplayDocTitle`) and `lang` are required (`STANDARD_VIOLATION` at `meta.title`/`meta.lang`), letterheads are refused (embedded PDF pages cannot be verified), an outline is always written (empty without headings or bookmarks), and krilla's findings while writing (a character without a glyph, a font whose license forbids embedding) fail with `STANDARD_VIOLATION`. The XMP metadata carries `pdfuaid:part 1`.
- **Not yet:** inline structure (`Span`, `Link`, `Em`, `Strong` inside a paragraph; needs inline runs), `Note`/`Reference`, `TOC`, `Formula`, `Headers` attributes for irregular tables, list numbering detection (`ListNumbering` is `None`), `BBox` on figures, PDF/A-2a/3a (tagging plus the PDF/A levels) and PDF/UA-2.

## Scripts, directions and fonts (Phase 6a)

Implemented 01.12.2026 (roadmap Phase 6, "Typography and i18n"):

- **Direction:** `dir?: 'ltr' | 'rtl' | 'auto'` on `Document` (IR `meta.dir`), `View`, `Text`, `Table` and `Cell`, inherited like HTML's `dir`. It sets the base direction of a text's bidi paragraphs (UAX #9; `text-start`/`text-end` follow it), the `rtl:`/`ltr:` variants and logical sides (`ps-*`, `me-*`, `border-s-*`, `start-*`), Taffy's `direction` (flex rows, grid columns, block alignment) and the column order of tables. `auto` resolves from the first strong character: per line of input for a `Text`, from the first text inside (skipping subtrees with their own `dir`) for a container, left to right without one. Without any `dir`, layout stays left to right and each line of text detects its direction, as before. Lines break in logical order and reorder per line (rule L2); brackets mirror in right-to-left runs. Text extraction stays logical: glyph runs are written in logical order, right-to-left words as `/ReversedChars` sequences of glyphs in paint order and multi-glyph clusters with `/ActualText`.
- **Scripts:** runs are itemized by bidi level, script and font and shaped with their script and the text's `lang`. Line breaking follows UAX #14 with ICU's dictionaries for Thai, Lao, Khmer and Myanmar (Rust feature `line-break-dictionaries`, on by default and in both bindings, so native and WebAssembly output stay identical; about 1.8 MB of the build, kept by the maintainer's decision of 02.12.2026).
- **Fallback chain:** the `font-family` stack (unknown names skipped, generic names as the default family), the default family (the first user font's, else the bundled one), then every registered family in registration order, user fonts before the bundled defaults. Each family contributes its best match for stretch, slant and weight. Per grapheme cluster the first covering font wins; emoji presentation (UTS #51: `Emoji_Presentation`, U+FE0F, keycaps, skin tone modifiers, tag and zero width joiner sequences) prefers color fonts, text presentation (also U+FE0E) fonts without color glyphs, each falling back to the other kind. Uncovered characters draw as `.notdef` and become one `MISSING_GLYPH` warning per character and render (`FONT_NOT_FOUND` in strict mode). Not yet: language-specific CJK font selection (`lang="ja"` vs `zh`) and per-script fallback lists beyond registration order.
- **Color fonts:** faces with `COLR`, `CBDT`, `sbix` or `SVG ` tables are color fonts (`FaceInfo::is_color`); krilla draws their glyphs as Type 3 glyphs with their text mapping. COLRv1 and CBDT are tested (Noto Color Emoji subsets); sbix and SVG glyphs go through the same krilla paths untested (no OFL test font).
- **Variable fonts:** a variable font is registered once (`FaceInfo::is_variable`). CSS matching covers the `wght`, `wdth`, `ital` and `slnt` ranges of its axes and static faces' `font-stretch`; the matched face becomes an instance at the requested values (clamped; `opsz` follows the font size in CSS pixels, as `font-optical-sizing: auto`), shaped with harfrust and embedded as its own subset by krilla. Explicit axes: `fontVariationSettings` (typed style, CSS syntax) and the arbitrary property `[font-variation-settings:'wght'_650]`; `font-stretch-*` utilities and typed `fontStretch` (keyword, percentage string or number). No synthetic bold or italic.
- **Rust API:** `ParagraphStyle::font_stretch` and `font_variations` (`FontVariation`), `Run::variations()`, `Paragraph::missing_characters()`, `FaceInfo::{stretch, is_variable, is_color}`, `WarningCode::MissingGlyph`.

## Errors and warnings

- `RentnerPdfError` with a stable `code` (`INVALID_DOCUMENT`, `FONT_NOT_FOUND`, `UNSUPPORTED_FONT`, `UNSUPPORTED_IMAGE`, `UNSUPPORTED_CLASS`, `LIMIT_EXCEEDED`, `INCOMPLETE_RENDER`, `ABORTED`, `STANDARD_VIOLATION`, `INTERNAL`, and since Phase 7a `ENGINE_CLOSED`; content taller than a page is a `FORCED_OVERSIZE` wrap diagnostic, not an error), a node `path` and, in development, the JSX source location (own runtime) or component stack (React path). `INCOMPLETE_RENDER` (since Phase 3) means the React render did not complete: markup with an error or pending Suspense boundary, or postponed parts. `ABORTED` (Rust `ErrorCode::Aborted` since Phase 4) is a cancelled render: a `signal`, the React path's `timeoutMs`, a cancelled stream or batch.
- Warnings (unsupported class, ignored variant, clipped overflow, missing glyph fallback; in tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT`) in `renderDetailed()`; `strict` promotes them to errors, except `IGNORED_VARIANT` and `NO_EFFECT`, which stay warnings (see D-08); since 02.12.2026 the error's `warning` field names the warning's code (Rust: `Error::warning()`; the bindings write `CODE[WARNING]: message`). `MISSING_GLYPH` (since Phase 6a) becomes `FONT_NOT_FOUND`. `UNSUPPORTED_SVG_FEATURE` becomes `UNSUPPORTED_IMAGE`.
- Panics never crash the host: native panics become `INTERNAL` errors (`catch_unwind` around every render of the Node-API binding since Phase 4); a panicked WASM instance is discarded and recreated.

## D-23 – Integration into existing projects

Goal: adding RentnerPDF to an existing React, TanStack Start, Bun or Node.js project takes one install and no build configuration in the common case.

| Environment                  | Integration                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                  |
| ---------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Node.js / Bun services       | `bun add @rentnerkev/pdf`; own JSX runtime via per-file pragma or a `jsxImportSource` in a dedicated tsconfig for a `pdf/` folder; return `new Response(pdf, { headers: { 'content-type': 'application/pdf' } })` from `Bun.serve`, Hono, Express, Fastify                                                                                                                                                                                                                                                                                                                                                   |
| React projects (server side) | `@rentnerkev/pdf/react` with the project's existing JSX config; components live next to the app's components and reuse `cn()`, tokens and context                                                                                                                                                                                                                                                                                                                                                                                                                                                            |
| TanStack Start               | Render inside a server function or server route that returns a `Response`; the native addon must stay out of client bundles and be kept external in the SSR/Nitro build: `rentnerPdf()` from `@rentnerkev/pdf/vite` (decision below). Verified in Phase 3 round 2 with a fixture in CI (Linux, Windows; Nitro `node-server` and `bun` presets, `vite dev`) and a copy of the TanstackDummy reference project (TanStack Start 1.169, React 19.3, Tailwind 4.3, Vite 8, Nitro 3, Bun 1.4; `bun` preset and `vite dev`, the copy imports Bun-only modules); the Cloudflare preset waits for the `workerd` entry |
| Next.js                      | `serverExternalPackages: ['@rentnerkev/pdf']` (verified with Next.js 16.4, `output: 'standalone'`). App Router route handlers run on Next.js' server-components React: the own JSX runtime there, or React components without hooks; React components with hooks in Pages Router API routes                                                                                                                                                                                                                                                                                                                  |
| Browser (React SPA)          | WASM build in a Web Worker: `createWorkerEngine()` and `serveRenderWorker()` from `@rentnerkev/pdf/worker`, `usePdf()` and `<PdfPreview>` from `@rentnerkev/pdf/react` (Phase 4 round 2, [browser preview](#browser-preview-phase-4-round-2)); bundler integration of the WASM glue waits for the `browser` export condition                                                                                                                                                                                                                                                                                 |
| Cloudflare Workers           | WASM via a `workerd` export condition (planned; not supported in Phase 3: the loader imports the glue by a computed specifier and reads the fonts from files)                                                                                                                                                                                                                                                                                                                                                                                                                                                |

| Option                                                                                                                                                               | Pros                                                                               | Cons                                                                       |
| -------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | -------------------------------------------------------------------------- |
| A. Documentation and recipes only                                                                                                                                    | No extra API surface                                                               | Users hit bundler pitfalls (native addon in client/SSR bundles) themselves |
| B. Recipes + a tiny optional Vite plugin (`@rentnerkev/pdf/vite`) that keeps the package SSR-external and gives a clear error if it is imported into a client bundle | Fixes the most common pitfall for Vite-based stacks (TanStack Start, React Router) | One more entry point to maintain                                           |
| C. Framework-specific adapters                                                                                                                                       | Polished per framework                                                             | Maintenance across fast-moving frameworks                                  |

**Recommendation:** B, decided in Phase 3 after testing whether the default Vite/Nitro behavior already handles the native addon correctly. If it does, stay with A.

**Decision (30.11.2026):** Accepted. The recipes are part of Phase 3; whether the optional Vite plugin is needed is decided there, after the TanStack Start/Nitro check.

**Decision (01.12.2026, Phase 3 round 2): B.** The check in TanStack Start 1.169.7 with Nitro 3.0.261103-rc and Vite 8.3.8 (the committed fixture and a TanstackDummy copy) showed that the default handling fails:

- Nitro bundles `@rentnerkev/pdf` into `.output/server/_libs` (it keeps only packages on its own list of native packages external, such as `sharp`). The build succeeds, but the server cannot read the bundled fonts (HTTP 500), and the native addon resolves only through the project's `node_modules` above `.output`. `vite dev` works without configuration.
- `traceDeps: ['@rentnerkev/pdf']` keeps the engine external and copies it with fonts and the platform binary, but then the app's components run on the bundled React and `react-dom/static` on the external copy: the first hook fails (`Cannot read properties of null (reading 'use')`). `react` and `react-dom` have to be external as well.
- An engine import in a client component only produces Vite warnings ("externalized for browser compatibility") and crashes in the browser. Server routes, server functions and route files that mix a component with server handlers keep the engine out of the client bundle.

`@rentnerkev/pdf/vite` therefore exports `rentnerPdf()`: a Vite plugin without a dependency on Vite or Nitro whose `nitro` property (Nitro 3 installs it as a Nitro module) adds `@rentnerkev/pdf`, `react` and `react-dom` (when installed) to `traceDeps`, and which fails a client build that imports `@rentnerkev/pdf`, `/react` or `/node`. Node.js and Bun services need no configuration; Next.js needs `serverExternalPackages` and no plugin. The same checks led to three package changes: literal font URLs and one literal `require` per platform package, so file tracers (Next.js output tracing, Nitro) copy the fonts and the binary, and `PdfBytes` (`Uint8Array<ArrayBuffer>`) as the type of rendered PDFs, so `new Response(pdf)` type-checks with TypeScript 7 and DOM types. Recipes: [`docs/recipes`](../recipes/README.md).

## Reusable templates

- **v1:** components (own runtime or React). Styles, fonts and images are cached per engine, so repeated renders of the same template are cheap.
- **Post-1.0 option:** `engine.prepare(template)` pre-resolves static parts in Rust; only if benchmarks show resolve/transfer dominating batches.
- **Post-1.0 option:** stored JSON templates with data bindings for non-developer workflows.

## Package entry points

| Subpath                                           | Content                                                                                                                                                       |
| ------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `@rentnerkev/pdf`                                 | Engine, components, factories, `createContext`/`useContext`, types. One `import` condition today; `browser`/`workerd` conditions that select WASM are planned |
| `@rentnerkev/pdf/jsx-runtime`, `/jsx-dev-runtime` | Own automatic JSX runtime                                                                                                                                     |
| `@rentnerkev/pdf/react`                           | React components, `renderToPdf`, and `usePdf`/`PdfPreview` for browser previews (optional peers `react`, `react-dom` ≥ 19)                                    |
| `@rentnerkev/pdf/node`                            | `themeFromCssFile()` (the planned `fontFromFile()` and `renderToFile()` were not built: `readFile` and `writeFile` do it; see the API review)                 |
| `@rentnerkev/pdf/tailwind.css`                    | Tailwind v4 `@theme` defaults and print `@utility` stubs for IntelliSense and theme sharing                                                                   |
| `@rentnerkev/pdf/tailwind-merge`                  | Config object for `extendTailwindMerge` (no dependency)                                                                                                       |
| `@rentnerkev/pdf/vite`                            | Optional Vite plugin `rentnerPdf()` (D-23 option B): Nitro `traceDeps` and a client-bundle guard                                                              |
| `@rentnerkev/pdf/worker`                          | Browsers: `createWorkerEngine()` on the page and `serveRenderWorker()` in a Web Worker (WASM backend, Phase 4 round 2)                                        |
| Planned, not shipped                              | `@rentnerkev/pdf/wasm` (explicit WASM entry; `createEngine({ wasmModule })` covers it today), `@rentnerkev/pdf/ai` (ecosystem documentation helpers)          |

## API review (Phase 7)

Review of 01.12.2026 (Phase 7a) over every export of the nine entries — runtime exports: main 45, `/jsx-runtime` 3, `/jsx-dev-runtime` 2, `/react` 20, `/node` 5, `/worker` 2, `/tailwind-merge` 2, `/vite` 2, plus `tailwind.css` and the types next to them — and over every IR field in `ir.generated.ts`. Rule for what is fixed here: non-breaking changes and renames that are clearly better and cheap before the first publication; everything else is a proposal for the maintainer. The freeze itself is not part of Phase 7a.

**Implemented in Phase 7a**

| Change                                                                                                                                                                                                                                                                                                                                        | Kind                               |
| --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------- |
| `Engine.registerFont()`, `close()`, `[Symbol.dispose]()`, `[Symbol.asyncDispose]()`; the same on `WorkerEngine` ([engine lifecycle](#engine-lifecycle-phase-7a))                                                                                                                                                                              | additive                           |
| **Rename:** `WorkerEngine.terminate(): void` → `close(): Promise<void>`; calls after it fail with `ENGINE_CLOSED` instead of `ABORTED`                                                                                                                                                                                                        | breaking, pre-release              |
| Error code `ENGINE_CLOSED` (TypeScript `RentnerPdfErrorCode`, Rust `ErrorCode::EngineClosed`)                                                                                                                                                                                                                                                 | additive                           |
| `FontSource` (`Uint8Array \| ArrayBuffer`) for `EngineOptions.fonts` and `registerFont`, like `ImageSource` and `PdfSource`; other values are a `TypeError` before an engine exists                                                                                                                                                           | additive                           |
| The IR types used by props (`Style`, `StyleLength`, `PageSize`, `Orientation`, `Dir`, `PageNumbering`, `PageNumberStyle`, `PageScope`, `MarkerSelect`, `NumberFormat`, `RunningTotals`, `TableFooter`, `TextAlign`, `HeaderScope`) exported by name from the main entry and `/react`; before, only through `ir.` and not at all from `/react` | additive                           |
| Worker protocol: `registerFont` request and `fontRegistered` reply (protocol tag stays `rentnerpdf-worker/1`: page and worker always come from one package version)                                                                                                                                                                           | additive                           |
| IR version negotiated first; both bindings export `irVersion()` and `createEngine` refuses a binding that reads another version (see [04 – IR versioning](04-architecture.md#ir-versioning-and-forward-compatibility-phase-7a))                                                                                                               | additive                           |
| Rust: `Engine::register_font`/`register_default_font` take `&self`; `Engine::fonts()`, `FontSet`, `RenderInput::with_fonts`; `Engine::faces()` returns `Vec<FaceInfo>`; the default family is the first registered font's (unchanged for `EngineOptions`)                                                                                     | breaking for the unpublished crate |
| Planning drift fixed: `defaultFont` is a boolean, `FontSource` exists, `UNBREAKABLE_CONTENT` never existed, `/node` has no `fontFromFile`/`renderToFile`, `/wasm`, `/ai` and the `browser`/`workerd` conditions are not shipped, the IR shape in 04                                                                                           | docs                               |

**Inconsistencies identified in the 01.12.2026 review**

- **Keyword spelling.** CSS-derived values are kebab-case (`scale-down`, `avoid-page`, `space-between`), standards keep their spec spelling (`pdf-a-3b`, Factur-X `EN 16931`, `/AFRelationship` `Alternative`), but `PageNumberStyle` (`lowerRoman`, `upperAlpha`) and `MarkerSelect` (`firstExcept`) are camelCase although CSS spells `lower-roman` and `first-except`. `PageNumberStyle` is also the type of a prop called `format`.
- **`header`/`footer` carry three meanings:** `Page.header`/`footer` are nodes, `Row.header`/`footer` booleans, and a data table's `footer` is a generated totals row (`{ label, className }`) while its `header` lives on the columns. Defaults differ by context too: `repeatFooter` is `true` for element tables and `false` for data tables (documented reason: the data footer shows the grand total).
- **Two `TextContent` types:** the main entry's `TextContent` (`string | number | bigint`, what `Text` concatenates) and `ir.TextContent` (`string | TextPart[]`).
- **`WorkerEngine` is a subset of `Engine`:** no `threads`, `stats()`, `renderSync`, `renderMany` or `renderToStream`. Intended (one render at a time, a browser has no use for streams), but undocumented as a rule; `usePdf` only needs `renderDetailed`.
- **Strict-mode errors use four codes:** class and value warnings become `UNSUPPORTED_CLASS`, role and alt text warnings `INVALID_DOCUMENT`, `MISSING_GLYPH` becomes `FONT_NOT_FOUND`, `UNSUPPORTED_SVG_FEATURE` `UNSUPPORTED_IMAGE`; the error does not say which warning it was (and `UNSUPPORTED_CLASS` is both a warning and an error code).
- **Timeouts:** the React path has `timeoutMs` (a ref'd timer, so a `use()` that never settles fails instead of letting Node.js exit), engine renders only `signal` (`AbortSignal.timeout` is unref'd).
- **`engineVersion()`** in the main entry reads the native addon only and throws where only WebAssembly loads (macOS, browsers); there is no per-engine version.
- **Names that collide or read oddly:** the factory `document()` shadows the DOM global in browser modules that import it; `RenderWarning.class` needs renaming when destructured; `WrapDiagnostic.page` is an index from 0 while `PageNumber` counts from 1.
- **Input types are mutable** (`DocumentInput.pages`, `children` as `T[]`) while props are `readonly`, so a `readonly NodeInput[]` built elsewhere does not type-check as children.
- **`Limits`** is the override shape (every field optional) and the defaults are not exported; **`bookmark: false`** becomes the magic IR value `{ level: 0 }`.
- Consistent and kept: option mistakes are `TypeError`/`RangeError` before an engine exists, document problems `RentnerPdfError`s; renders are async except `renderSync`; `themeFromCss` is sync and `themeFromCssFile` async (I/O); `usePdf` returns `{ state }` like the repo's hooks.

**Breaking changes proposed in the 01.12.2026 review**

1. Keyword values in CSS spelling: `PageNumberStyle` → `decimal | lower-roman | upper-roman | lower-alpha | upper-alpha`, renamed `PageNumberFormat`; `MarkerSelect` `firstExcept` → `first-except`. IR, props, markup and one corpus fixture change; output does not.
2. Data-table `footer` → `totals: { label?, className? }`, so `footer` always means a page region or a footer row.
3. Rename the props' `TextContent` → `TextValue`.
4. Replace `engineVersion()` with `Engine.version` (native, WebAssembly, and the worker reports it in `ready`).
5. Readonly arrays in the input types (`readonly NodeInput[]`); only code that mutates `renderToIr()` results breaks.
6. `RenderWarning.class` → `className`, `WrapDiagnostic.page` → `pageIndex`.
7. IR: `bookmark: false` instead of `{ level: 0 }`.
8. Strict errors carry the warning code they came from (`RentnerPdfError.warning`, additive), or one `STRICT` code (breaking); proposal: the additive field.

**Internal exports identified in the review.** The theme reader's limits `MAX_THEME_FILES`, `MAX_IMPORT_DEPTH`, `MAX_THEME_FILE_BYTES`, `MAX_THEME_BYTES` are tuning constants documented in [07](07-security.md). The Vite plugin uses `NITRO_TRACE_DEPS` internally. The generated IR types `DataChannel` and `ChannelRange` describe the columnar wire format. Users extending the merge config use `isLineCount`. The Rust crate exposes `text` (`Engine::layout_paragraph`, `FontId`, `ParagraphStyle`) and `markup` for tests and tools.

**`@experimental` candidates** (exempt from SemVer in 1.x until promoted): `@rentnerkev/pdf/worker` (protocol and API), `usePdf`/`PdfPreview`, `@rentnerkev/pdf/vite` (follows Nitro's fast-moving module API), `renderToStream` (the chunking stays, incremental output may change timing), `RenderInput::with_fonts`/`FontSet` (Rust), and the optional Dutch hyphenation patterns (`hyphenation-dutch`).

**Decisions for the maintainer** (decided 02.12.2026)

- [x] Freeze the TypeScript API at the current surface plus the accepted proposals above (which of 1–8?). **All eight accepted** and applied: `PageNumberFormat` and `first-except` (IR, Rust serde names, props, markup, React path, corpus fixture; PDF output unchanged), data-table `totals`, `TextValue`, `Engine.version` on native, WebAssembly and worker engines (`ready` carries it; `engineVersion()` is gone), readonly lists in the input types (the IR generator writes `ReadonlyArray`), `RenderWarning.className` and `WrapDiagnostic.pageIndex` (Rust: `WrapDiagnostic::page_index()`), IR `bookmark: false` (`{ level: 0 }` is now `INVALID_DOCUMENT`), and `RentnerPdfError.warning` (additive, no `STRICT` code). The API is frozen at this surface, the experimental parts excepted.
- [x] Remove the internal exports listed above before 1.0. The theme reader's limits (including `MAX_IMPORTS_PER_FILE`) were removed from `/node`, `NITRO_TRACE_DEPS` from `/vite`, and `DataChannel` and `ChannelRange` from the `ir` namespace. The usage guide documents the remaining channel fields as wire details.
- [x] Mark the `@experimental` candidates (JSDoc `@experimental` and a docs badge). **Marked** in JSDoc (Rust: rustdoc and the Cargo feature comments) and in the usage guide, which states that experimental parts are exempt from SemVer in 1.x until promoted.
- [x] Lifecycle: keep `close()` cancelling renders in progress (alternative: drain, with an `abort` option). **Kept.**
- [x] IR v1: accept the forward-compatibility rules in [04](04-architecture.md#ir-versioning-and-forward-compatibility-phase-7a), including "must understand" for unknown fields and `null` only where it has a meaning. **Accepted.**
- [x] IR v1: flip `IR_VERSION` to 1 (Rust and TypeScript together) with the release candidate; v0 documents are then refused with the version error. **Accepted;** the flip is a release candidate preparation step, `IR_VERSION` is still 0.
- [x] Keep the worker protocol tag at `rentnerpdf-worker/1` until the first publication, then bump it with every protocol change. **Kept** (the `version` field in `ready` is additive).

Also decided on 02.12.2026: D-18, npm only (a crates.io release is revisited after 1.0, see [09](09-delivery.md#d-18--publish-the-rust-crate)); the Dutch hyphenation patterns stay optional (`hyphenation-dutch`); upstream bug reports and a stricter cargo-deny policy are not pursued for now.
