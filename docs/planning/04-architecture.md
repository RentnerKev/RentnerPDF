# 04 – System architecture

Status: D-03, D-05, D-06 and D-11 **Accepted** (30.11.2026; D-03 validated by Spike A, D-06 decided by Spike C). Decisions: D-03 (layout and pagination model), D-05 (repository layout), D-06 (bindings and transfer), D-11 (memory model).

## Overview

```text
 TypeScript (web/)                                Rust (core/)
┌──────────────────────────────┐   one call    ┌──────────────────────────────────────────────────────────┐
│ Own JSX · React (static) ·   │──────────────▶│ Binding (napi-rs | wasm)                                 │
│ factories · className        │  IR + asset   │   decode IR, validate, enforce limits, map errors        │
│                              │  buffers      ├──────────────────────────────────────────────────────────┤
│ Engine wrapper (Promise,     │               │ Engine (caches: fonts, shaped runs, styles, images)      │
│ AbortSignal, streams)        │◀──────────────│                                                          │
└──────────────────────────────┘  PDF bytes    │ 1 Resolve   IR → arena tree, computed styles, assets     │
                                               │ 2 Text      itemize → shape (parallel) → break lines     │
                                               │ 3 Layout    measure → fragment into pages (regions)      │
                                               │ 4 Paint     fragments → display list per page            │
                                               │ 5 Write     display list → PDF (fonts, images, tags)     │
                                               └──────────────────────────────────────────────────────────┘
```

Key boundaries:

- **IR (input contract):** versioned, JSON-compatible document description. Independent of TypeScript and of internal Rust types.
- **Fragment tree (layout output):** positioned boxes per page. Independent of the PDF writer.
- **Display list (paint output):** glyph runs, paths, images, links, structure tags per page. The only thing the PDF backend sees. This keeps the PDF library replaceable and allows future outputs (PNG previews, SVG) without touching layout.

## D-05 – Repository layout

Rentner-Rules (hybrid profile) prescribe one root JS/TS manifest, TypeScript under `web/`, Rust under `core/`, and allow a Cargo workspace for real crate boundaries. RentnerPDF has real boundaries: the engine library and two binding `cdylib`s with different dependencies.

```text
RentnerPDF/
├── package.json              # @rentnerkev/pdf: exports, scripts, optionalDependencies
├── bun.lock
├── bunfig.toml               # [fmt], [test] root = web/src/tests
├── tsconfig.json             # + tsconfig.type-tests.json
├── .oxlintrc.json
├── cliff.toml
├── web/
│   └── src/
│       ├── index.ts          # public entry
│       ├── engine/           # Engine wrapper, backend loader (native/WASM), errors
│       ├── nodes/            # factories, components, public types, ir.generated.ts
│       ├── jsx/              # jsx-runtime, jsx-dev-runtime, element resolution
│       ├── react/            # React components + renderToPdf (react-dom/static)
│       ├── tailwind/         # tailwind.css theme, tailwind-merge config, themeFromCss bindings
│       ├── node/             # node:fs helpers (fontFromFile, renderToFile)
│       ├── ai.ts             # ecosystem documentation helpers
│       └── tests/
├── core/
│   ├── Cargo.toml            # virtual workspace (resolver 3), shared deps and lints
│   ├── Cargo.lock
│   ├── rust-toolchain.toml
│   ├── deny.toml
│   ├── crates/
│   │   ├── rentnerpdf/       # engine library (all layout/text/PDF logic)
│   │   ├── rentnerpdf-napi/  # Node-API binding (cdylib)
│   │   └── rentnerpdf-wasm/  # WASM binding (cdylib), per D-06
│   └── fuzz/                 # cargo-fuzz targets (not a workspace member)
├── npm/                      # platform package manifests (napi-rs layout)
├── tests/
│   ├── fixtures/             # shared IR contract fixtures + corpus assets
│   └── visual/               # approved reference renders
├── benchmarks/               # own package.json (competitor libraries isolated)
├── playground/               # own package.json (Vite + WASM), like sibling packages
├── docs/
│   ├── usage.md
│   └── planning/
└── .github/
```

| Option                                                                     | Pros                                                                               | Cons                                                                                   |
| -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| A. Rentner-Rules hybrid default (`web/` + `core/`, root manifest) as above | Consistent with the conventions, no special case, one entry point for all commands | `web/` is a slightly odd name for a Node/Bun library                                   |
| B. napi-rs default (Cargo and TS mixed at the root, `src/` + `src/lib.rs`) | Matches napi-rs templates                                                          | Mixes languages in one tree, violates the hybrid rules                                 |
| C. Full monorepo (`packages/*`, `crates/*`, several `package.json`)        | Scales to many packages                                                            | Duplicate manifests without a real need; platform packages are generated, not authored |

**Recommendation:** A. Start with three crates; split the engine crate only when compile times or a genuine reuse case justify it (for example a standalone `rentnerpdf-ir` for a CLI or Python binding).

Module layout inside `rentnerpdf` (Rust profile: `name.rs` + `name/`):

```text
src/
├── lib.rs        # facade: Engine, RenderOptions, Error
├── engine.rs     # caches, thread pool, render pipeline orchestration
├── ir.rs         # ir/ (serde types, decode, validate, limits, versioning)
├── style.rs      # style/ (computed style, units, className parser, variants, theme, CSS @theme reader, colors)
├── markup.rs     # markup/ (parser for the React static-render dialect, D-09 option D)
├── fonts.rs      # fonts/ (registry, matching, fallback)
├── text.rs       # text/ (itemize, shape, line breaking, hyphenation)
├── layout.rs     # layout/ (arena tree, flow, flex/grid adapter, table, pagination)
├── assets.rs     # assets/ (raster, svg, pdf letterheads, engine cache)
├── svg.rs
├── paint.rs      # paint/ (display list)
├── pdf.rs        # pdf/ (display list → PDF writer)
└── error.rs
```

## Document IR (the contract)

- **Owner:** Rust serde types are authoritative (Rust validates). TypeScript types for the raw IR are generated from them and committed as `web/src/nodes/ir.generated.ts`; CI checks drift. Public ergonomic TS types are hand-written and type-checked against the generated IR types.
- **Shape:** `{ v: 1, meta, theme?, pages: [...], assets: [...] }` with nodes like `{ t: 'view', cls?, style?, role?, c: [...] }` (`cls` carries the `className` string). Short keys keep the payload small; the TS API hides them.
- **Assets:** fonts and images are not inlined. The IR references them by index; bytes travel as separate buffers (zero-copy in native). Content hashes key the engine caches.
- **Evolution:** a schema version field; unknown optional fields are ignored, unknown node types are an error unless marked optional. Wide integers do not occur (coordinates are `f32`/`f64` in points; counts are bounded by limits).
- **Semantics included from v0:** `role` (h1–h6, p, list, table header, figure, artifact), `alt`, `lang`, `id` (anchors). Required later for PDF/UA; free to carry now.

## D-03 – Layout and pagination model

The defining feature of a document engine is **fragmentation**: content that does not fit must continue on the next page with correct semantics (table headers repeat, lines do not split mid-glyph, keep-together is honored). Browser engines treat this as an afterthought; React-PDF lays out on an infinite canvas and slices afterwards. Taffy (the obvious flexbox/grid candidate) has no fragmentation support (see [03 – Technology](03-technology.md)).

| Option                                                                                                              | Pros                                                                                                    | Cons                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------- |
| A. Taffy only: lay out on an infinite page, slice at page boundaries                                                | Little custom code                                                                                      | Wrong results for repeated headers, keep rules, row splitting, page-relative sizes; the React-PDF problem class |
| B. Custom fragmentation-aware engine; Taffy's flexbox/grid algorithms run inside our own tree via its low-level API | Correct pagination semantics where documents need them; reuse of a well-tested flex/grid implementation | Integration work; flex/grid fragmentation needs explicit rules                                                  |
| C. Fully custom engine including flexbox and grid                                                                   | Total control                                                                                           | Re-implementing CSS flex/grid is a multi-year correctness effort                                                |

**Recommendation:** B.

Model:

1. **Measure:** intrinsic sizes (min/max-content) per node, cached by (node, constraints).
2. **Fragment:** every breakable formatting context implements a region protocol: given the remaining space on the current page, it returns `Full(size)`, `Partial(size, continuation)` or `Wrap` (nothing fits, move to the next page). This is the proven model of QuestPDF ("space plans") and Typst ("regions").
3. **Guaranteed progress:** if content cannot fit an empty page, a documented fallback applies (scale/clip/force-split) with a warning, so pagination always terminates.

Fragmentation rules per formatting context (v1):

| Context                          | Breaks                                                                                                                                                                                              |
| -------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Flow (block)                     | Between children; children fragment recursively                                                                                                                                                     |
| Paragraph                        | Between lines; widows/orphans honored                                                                                                                                                               |
| Table                            | Between rows; header/footer rows repeat; a row taller than a page is forced with a diagnostic in v1 (splitting it is a later option)                                                                |
| Flex column                      | Between items when sizes do not depend on the available block size (laid out once at full height, split at item boundaries)                                                                         |
| Flex row / grid                  | Between lines/rows; each line is atomic in v1 and a line taller than a page is forced with a diagnostic. Fragmenting a line's items in parallel (sidebar + main continuing together) comes after v1 |
| Image, SVG, canvas, `keep` group | Atomic                                                                                                                                                                                              |

Header/footer and page counters: headers and footers are measured first (with placeholder widths for page numbers), the body is paginated into the remaining content box, then headers/footers are painted with final values. If a header's height changes after resolution (for example a running `marker`), a bounded re-run fixes it. Implemented in Phase 2 round 2 as described under "Page templates and placeholders" below.

**Decision (30.11.2026):** Accepted. [Spike A](spikes/a-pagination.md) implemented the region protocol with continuation state and Taffy 0.16's low-level API on our own tree: repeated table headers, running totals, keep rules, widows/orphans and "page x of y" fit the model, and 5,000 random documents passed all invariants (termination, completeness, order, totals). The property-test generators and invariants become part of the layout code in Phase 1, including the wrap-diagnostics invariants; `renderDetailed()` exposes the diagnostics in Phase 2.

Implementation details settled in Phase 1 step 4 (`core/crates/rentnerpdf/src/layout`):

- **Box tree and sizing:** one arena node per page and IR node (D-11) with a Taffy 0.16.1 style converted from the computed style (`em` resolved, `%` relative, `calc(100% - 20mm)` as a Taffy calc handle). Taffy's block, flexbox and grid algorithms run through the low-level API; text leaves are shaped once and measured by the text pipeline (min-content, max-content, height for a width). Each page template is laid out once at its content width with unlimited height. The page box is a block formatting context (`flow-root`) whose vertical padding repeats on every page and whose minimum height is one content area, so `grow` and `mt-auto` reach the bottom of a page that is not full. `inline`/`inline-block` lay out as blocks, `inline-flex`/`inline-grid` as flex/grid, `order` reorders flex and grid items.
- **Margin collapsing:** CSS 2 collapsing in block flows (siblings, parent with first/last child when no padding or border separates them, empty boxes), done by Taffy's block algorithm; flex and grid items never collapse. Pagination keeps the space between two siblings from the continuous layout, so collapsed margins and gaps survive fragmentation. Space adjoining an unforced break is truncated; after a forced break it is kept (CSS Fragmentation 3, §5.2). Space after the last content of a page's flow (the last child's bottom margin) is truncated too, so it never moves content to another page.
- **Fragmentation:** block containers, flex columns and the page break between children, which fragment themselves; text breaks between lines; flex rows and grids break between atomic bands: one band for a flex row without wrapping, one per flex line of a wrapping row and one per grid row, rows joined by a spanning item forming one band. A line or row is a run of consecutive items in layout order that ends where the next item wraps back along the main axis; vertical overlap alone misgroups items that a margin, an alignment or an empty box moves below a later item of their line. Bands therefore keep document order unless the layout reorders items (`wrap-reverse`, explicit grid placement); boxes with an explicit `height`/`max-height` and empty boxes are atomic. Split boxes are sliced (`box-decoration-break: slice`): the top border and padding belong to the first fragment, the bottom ones to the last, other fragments reach the bottom of the content area. `position: relative` offsets are painted without moving siblings; absolutely positioned boxes are painted whole with the first fragment of their containing block. For children of a page, the page box is the containing block: `top`, `right`, `bottom` and `left` are measured from the paper edges, also when the page has padding (percentages of `top`/`bottom` still refer to the flow height).
- **Rules:** `break-before-page`/`break-after-page` (ignored at the top of a page and after the last box); `break-after-avoid` (`keep-with-next`) and `break-before-avoid`: when a box cannot start on a page, the break moves back over avoid boundaries while the box before it is not the first content of its page; `break-inside-avoid` keeps a box on one page if it fits (forced breaks inside still apply); `widows`/`orphans` default to 2 and inherit. Breaks of a first or last child propagate to its parent.
- **Diagnostics model:** every move or forced placement records a `WrapDiagnostic { page, path, reason }` with `KeepWithNext`, `KeepTogether`, `KeepTogetherTooTall`, `WidowsOrphans`, `DoesNotFit` or `ForcedOversize`. `renderDetailed()` exposes them since Phase 2 round 2 (see "Wrap diagnostics" below).
- **Paint:** backgrounds and borders become filled rectangles (borders solid, corners square); `rounded-*`, dashed borders, opacity groups and overflow clipping wait for paths and groups in the display list.
- **Tables (Phase 2 round 1):** a table box runs its own layout mode inside Taffy's low-level API (`layout/table`): columns take fixed, percentage, `fr`, `auto`, `min-content` and `max-content` widths from the cells' min-content and max-content widths (never narrower than the longest word; spanning cells widen their columns in proportion to the columns' max-content widths; without `fr` columns, `auto` columns take the free space like an HTML table at full width); rows take their tallest cell, and a cell spanning rows adds what it needs to its last row. Cells are block boxes laid out by Taffy at their final size and record the free space above their content for `vertical-align`. Rows and cells are atomic in pagination. Header rows and footer rows each form one block; body rows form blocks that row spans join. The region protocol places, per page: the header (repeated unless `repeatHeader` is false), on continuation pages the brought-forward row, as many body blocks as fit while reserving space for the carried-forward row and the repeated footer, then those; the continuation is `Cont::Table { next, sums }` with the running sum per column (Spike A). Breaks move back over `break-after-avoid`/`break-before-avoid` rows (`KeepWithNext`), `break-before-page`/`break-after-page` rows force one, a table that cannot start with its header, one block and the reserve moves (`DoesNotFit`), and a block taller than a page is forced (`ForcedOversize`); splitting a tall row across pages (cells continuing in parallel) comes later. A table without body rows is atomic. The generated total rows are boxes outside the table's children: they take part in column sizing with the widest running sum, and their sums are shaped per placed fragment after pagination (the mechanism D-10 placeholders can reuse).
- **Images (step 5b):** an image is an atomic replaced leaf (`layout/image.rs`, Taffy's `item_is_replaced`). Its used size follows CSS 2.2 for replaced elements with a natural aspect ratio (§10.3.2, §10.4 including the min/max table, §10.6.2), computed on the content box with border-box sizes, with Tailwind's preflight `max-width: 100%`. Percentage widths make it a compressible replaced element whose min-content contribution is zero, so flex items shrink it. `object-fit`/`object-position` place it in the content box when painting; `cover` and `none` clip to it. Image headers are read once per asset before layout (`assets/raster.rs`: signature sniffing, natural size, the pixel limit); krilla embeds JPEGs and opaque non-interlaced PNGs without decoding and reports decoding errors with a location that maps back to the node's IR path.
- **Assets (Phase 2):** `assets.rs` reads every buffer a node references once per render, as the kind its first node needs: raster images (image nodes), SVGs (SVG nodes, parsed by usvg and drawn by krilla-svg) and PDFs (page letterheads, embedded by krilla's `pdf` feature through hayro-write). A buffer referenced as two kinds is `INVALID_DOCUMENT`. Without its `rayon` feature krilla decodes PNG, GIF and WebP pixels when an image is created, so the pixel limit is checked on the file header (`imagesize`) before krilla sees the bytes. SVGs and letterhead pages are replaced boxes and background items like images: an SVG uses the image leaf with its own natural size and its `preserveAspectRatio` as the default fit; a letterhead is a `PdfPage` display item painted after the page background on every page of its template.
- **Asset cache (Phase 2, D-11):** the engine owns a content-addressed cache (`assets/cache.rs`) of decoded krilla images, parsed SVG trees and parsed PDFs. Entries are found by a 64-bit hash of the bytes and confirmed by comparing the bytes, so a hash collision cannot return another asset; the cache is bounded by `EngineOptions.cache.max_image_bytes` (default 64 MiB; cost = source bytes plus an estimate of the decoded pixels or the parsed tree) and evicts the least recently used entries. Failed reads are not cached. The mutex is held only for lookups and inserts, never while decoding, so concurrent renders on one engine do not serialize on it; two renders that miss the same asset at once both decode it and the second insert returns the first entry. Registering a font drops the parsed SVGs and the font database usvg uses, because SVG text is laid out at parse time.
- **Navigation (Phase 2):** `navigation.rs` validates `id`, `href` and `bookmark` for the whole document while decoding and gives each box an optional `Navigation` (anchor name, link target, outline entry). Painting records a clickable area per page fragment of a link box and the first fragment's position of every anchor and outline entry; the display list carries them next to the drawing items, and the writer turns them into link annotations, named destinations and the outline (nested by level). The layout snapshots dump them, since the visual suite cannot see them.
- **Page templates and placeholders (Phase 2 round 2):** headers and footers are subtrees of their own in the box tree, each under an implicit root with the page's width and horizontal padding, so they line up with the content and inherit the page's styles. Layout runs in passes (`layout.rs`): headers and footers are measured first, with placeholder texts shaped from estimates (the template's first page number, the number of templates as page count, a marker's first value); the space reserved for each is the tallest it has been so far. Each page's content area is its template's content box minus the reserved header and footer of the page's variant, picked per field from `last`, `first`, `odd`/`even` and the template (`layout/template.rs`). The paginator fills pages in these areas; when a template's content ends on a page whose `last` variant has a different area, the page is placed again in that area, and if the rest does not fit, the page ends where that area would and the content continues on a new last page. After pagination, the facts of every page (number, section and document counts, the first/last/start values of each marker from the fragments and the subtrees of atomic ones, `layout/fields.rs`) fill the placeholders: headers and footers with placeholders are laid out again per page with their page's values and painted (`layout/regions.rs`); texts with placeholders in the content take the values of the page they start on. If a header or footer needs more room than reserved, or a content text's values differ from those it was measured with, the document is laid out again with the new values (bounded re-run, at most three passes; reserved heights only grow, so the passes converge). Painting fills content placeholders per page (a repeated table header row shows each page's number). Page labels go to krilla's `PageLabel` when a template sets `numbering`.
- **Wrap diagnostics (Phase 2 round 2):** the internal `WrapDiagnostic` became the public `rentnerpdf::WrapDiagnostic` (`page()`, `path()`, `reason()`, `message()`) in `RenderOutput.diagnostics`; napi and WASM pass `{ page, path, reason, message }` with the reason as a stable string (`KEEP_WITH_NEXT`, …), and the TypeScript layer adds the JSX source like for warnings. Only the last layout pass reports.
- **Tests:** scenario and property tests live next to the private algorithm in `src/layout/tests/` (random documents with nested block, flex, grid and fixed-height boxes, keep/break classes, tables, headers and footers with page numbers and markers, first and last variants and restarted numbering on small pages; invariants for progress, completeness and order, the content area, widows/orphans, keep and break rules, diagnostics, tables, the variant each page shows, page numbers and counts, and markers against the content; appending content never reduces the page count without `last` variants). CI runs 64 cases per property; 5,000 cases passed locally.

## D-11 – Memory model

| Concern               | Approach                                                                                                                                                                                                                                                                                                                     |
| --------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Per-render structures | Index-based arena (`Vec`-backed, `u32` ids) for the node and fragment trees; dropped as a whole after the render. No `Rc`/`RefCell` graphs                                                                                                                                                                                   |
| Strings               | Interned family names, `className` strings and repeated texts; text content borrowed from the decoded IR where possible                                                                                                                                                                                                      |
| Fonts                 | Shared `Arc<[u8]>` buffers parsed zero-copy; one subset per font per document                                                                                                                                                                                                                                                |
| Caches                | Engine-scoped, immutable entries behind cheap clones, bounded by entry count or bytes (LRU), observable via `engine.stats()`                                                                                                                                                                                                 |
| Images                | Decoded images, parsed SVGs and letterhead PDFs cached by content per engine (bounded, LRU; `cache.imageBytesMax`, default 64 MiB)                                                                                                                                                                                           |
| Output                | Preallocated `Vec<u8>` handed to JS without copy (native)                                                                                                                                                                                                                                                                    |
| Large documents       | Layout fragments and display lists are released as soon as a page is handed to the writer, so layout memory stays bounded. krilla currently keeps the whole document until `finish()` (peak ~3–4× output size); streaming output into `io::Write` is an upstream contribution target, measured in Spike D (S11: 5,000 pages) |
| WASM                  | Linear memory grows and never shrinks; long-lived WASM engines keep their peak. The wrapper offers `engine.dispose()` and documents recreation for bursty workloads                                                                                                                                                          |

The allocator for native builds (system vs mimalloc) is a measured decision in Phase 4, not an assumption.

## Concurrency model

- **Native:** `render()` returns a Promise immediately; work runs on an engine-owned Rust thread pool (sized by `threads`, default = available cores). Inside a render, shaping, subsetting, image work and stream compression run in parallel; pagination is sequential. `renderMany()` schedules whole documents on the same pool with bounded admission (backpressure), so N concurrent requests cannot oversubscribe the machine.
- **WASM:** single-threaded by default. The browser wrapper offers a Web Worker helper so rendering never blocks the UI thread. A threaded WASM build requires cross-origin isolation and is post-1.0.
- **Cancellation:** `AbortSignal` sets an atomic flag checked at page and paragraph granularity.

## D-06 – Bindings and boundary transfer

Native first, WASM as the universal fallback. Two questions: which binding toolchain for WASM, and how the IR crosses the boundary.

Binding toolchain options:

| Option                                                                                                                                        | Pros                                                                                                                               | Cons                                                                                                                                                                                            |
| --------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| A. napi-rs v3 for native **and** its WASI targets (`wasm32-wasip1-threads`, threadless `wasm32-wasip1` with a `workerd` entry since mid-2026) | One binding codebase; napi-rs generates loaders, platform packages and a WASM fallback for unsupported platforms (StackBlitz etc.) | Threaded build needs `SharedArrayBuffer` (COOP/COEP) in browsers; the threadless Workers path is only months old and napi-rs itself lists edge isolates as "host-specific"; WASI shim adds size |
| B. napi-rs v3 for native + a thin wasm-bindgen crate for `wasm32-unknown-unknown`                                                             | Proven in browsers and Cloudflare Workers without isolation headers (takumi and resvg-js use exactly this split); usually smaller  | Two binding crates (both thin; the engine is shared)                                                                                                                                            |
| C. WASM everywhere, no native packages                                                                                                        | One artifact, trivial distribution                                                                                                 | Slower, no real multithreading in Node/Bun, 4 GB memory ceiling; contradicts the native-first positioning                                                                                       |

Relevant facts (research 30.11.2026):

- napi-rs v3 is current (`napi` 3.16.x, `@napi-rs/cli` 3.11.x). Returning a `Vec<u8>` as `Buffer` is zero-copy; borrowed input slices are only valid during a synchronous call, so async renders copy assets once into the engine's content-addressed cache (repeated renders reference them by hash and pay no copy).
- `AsyncTask` runs on the libuv threadpool and an `AbortSignal` only cancels work that has not started. RentnerPDF therefore uses its own pool and a cooperative cancellation flag (see [concurrency](#concurrency-model)).
- Bun implements Node-API itself; napi-rs rates Bun "best effort" and has open reports. Bun gets its own non-optional CI lane. `bun build --compile` only embeds `.node` files reached through a literal `require()`, so the loader needs a static-path variant for single-file executables.
- Deno loads Node-API addons from npm with `nodeModulesDir` and `--allow-ffi`. Deno Deploy should use the WASM build.
- Cloudflare Workers: 64 MiB uncompressed script size (since 04.09.2026), 128 MB memory per isolate shared by JS and WASM, WASM must be imported as a module. Vercel Edge has 1–4 MB gzip limits and Vercel itself now recommends the Node.js runtime, so it is not a design target.

Transfer options (Spike C measures them; revised 30.11.2026 to include more efficient alternatives):

| Option                                | Idea                                                                                                                                                                | Pros                                                                                                       | Cons                                                                                                  |
| ------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| a. JSON                               | `JSON.stringify` → `serde_json` with borrowed strings                                                                                                               | Simplest, engine-native stringify is very fast, debuggable, same path native/WASM                          | Text size; numbers and repeated strings re-parsed                                                     |
| b. JSON + columnar data channel       | Structure as JSON; large tabular data (`Table data`, running totals) as columns: numbers in typed arrays (zero-copy buffers), strings in one UTF-8 buffer + offsets | Removes the bulk of large business documents from JSON; small, self-contained addition; still one IR model | Two encodings to keep in sync for tables only                                                         |
| c. Compact binary IR                  | Own tag/length encoding with a string table, written by our JS encoder via `TextEncoder.encodeInto` into a reusable buffer; zero-copy decode in Rust                | Smallest payload, fastest decode, interns repeated `className` strings                                     | A JS-implemented encoder can lose against native `JSON.stringify`; more code; needs a debug dump tool |
| d. MessagePack (for example msgpackr) | Off-the-shelf binary                                                                                                                                                | Known quantity                                                                                             | A dependency (violates zero-deps); measured as a reference only                                       |
| e. Direct N-API object conversion     | napi-rs reads JS objects field by field                                                                                                                             | No intermediate format                                                                                     | Thousands of N-API calls for large trees; native-only; reference only                                 |
| f. React markup (React path only)     | Custom-element markup from `react-dom/static`, parsed in Rust                                                                                                       | Required by D-09 option D anyway                                                                           | Text format; measured as part of Spike E                                                              |

Rules that keep the architecture simple:

- **One IR model.** Every encoding decodes into the same Rust types behind one decoder interface; layout never knows how the document arrived.
- **Measure end to end:** JS tree construction + encoding + crossing + decoding, native and WASM, on S2, S4, S8 and S12 (see [06](06-performance.md)), plus JS heap peak and code size.
- **Decision rule:** pick the simplest option within ~10 % of the fastest. A binary format (c) is only adopted if it wins at least ~20 % end to end on large documents.

There is no authoritative napi-rs benchmark for large trees. Indirect evidence (oxc-parser serializes its AST as a JSON string by default and offers a faster experimental raw-buffer transfer) suggests serialization cost dominates boundary cost for large payloads, so it must be measured with our own documents. In WASM, strings additionally need UTF-16 → UTF-8 encoding into linear memory, which favors byte-oriented formats; Spike C quantifies this.

**Recommendation:** binding option B; transfer **a + b** as the expected outcome (JSON for structure, columnar channel for bulk table data), with c only if the decision rule triggers. Assets always travel as separate buffers. Phase 0 includes a one-day check of option A's threadless WASI build on Cloudflare Workers (size, startup, correctness); if it matches wasm-bindgen, drop the second binding crate.

**Decision (30.11.2026):** Accepted: binding option B and transfer **b** ([Spike C](spikes/c-boundary-transfer.md)).

- The structure is `JSON.stringify` of the IR objects, decoded by serde visitors with borrowed strings (a node's `t` comes first).
- `Table data` columns travel in the columnar channel, referenced from the JSON as `{at, len}`: text cells as one UTF-8 buffer with UTF-16 end offsets, integer minor units in one `Float64Array`. Assets stay separate buffers.
- On WASM the JSON travels as UTF-8 bytes; the native string transport is a binding detail decided in Phase 1. Phase 1 starts with UTF-8 bytes on both bindings (one encoder path, `TextEncoder`); Phase 4 re-measures a string transport for Node.js.
- The compact binary IR (c) stays the documented upgrade path. Phase 4 re-measures S8, S11 and S12 with the real pipeline; switch when boundary transfer exceeds about 5 % of end-to-end render time or the S13 event-loop budget.
- The one-day WASI check of option A did not run in Phase 0; it moves to Phase 1 together with the WASM build.

Settled in Phase 1 step 5b (01.12.2026):

- **Asset channel:** image bytes travel as a list of buffers next to the UTF-8 JSON, which references them by index (`asset`); bytes never enter the JSON. The TypeScript encoder sends each buffer object once. The engine takes owned buffers (`RenderInput::new(ir).with_assets(…)`): the napi binding copies each asset once on both the synchronous and the asynchronous path (borrowed JavaScript memory is only valid during a call, and krilla keeps image data until the PDF is written), the WASM binding copies each `Uint8Array` into linear memory once. The engine-scoped, content-addressed asset cache (Phase 2) lets repeated renders skip decoding and parsing; the copy across the boundary itself remains.
- **WASM build:** wasm-bindgen `--target web` for every runtime. It is ES module glue without Node.js APIs that accepts the module as bytes, a URL or a compiled `WebAssembly.Module`, so the same files load in Node.js, Bun, browsers and Cloudflare Workers; `--target nodejs` (CommonJS, `fs`) and `--target bundler` (needs ESM integration of `.wasm` in the host) each cover only part of that list. The CLI version must equal the `wasm-bindgen` crate in `core/Cargo.lock`; `bun run build:wasm` checks it, CI downloads the release binary and verifies its SHA-256. The generated declarations are committed (`web/src/wasm/binding.generated.d.ts`) and drift-checked like the napi typings.
- **Size:** the `raster-images` feature of krilla (PNG, JPEG, GIF and WebP decoders: png, zune-jpeg, gif, image-webp) grows the `wasm-bindgen` output from 6,018,119 to 6,683,409 bytes (+11 % raw; gzip 1,587,903 → 1,804,065, +14 %; brotli 1,079,965 → 1,225,087, +13 %). krilla offers the four formats only together. The release recipe keeps the name section; `--remove-name-section --remove-producers-section` would save about 19 % raw and 8 % gzip at the cost of function names in panic traces (a separate decision).
- **Size, Phase 2 (01.12.2026):** krilla-svg (usvg with its text shaping, resvg and tiny-skia for filters) grows the release output from 6,676,539 to 9,125,697 bytes (+37 % raw; gzip 1,800,804 → 2,609,376, +45 %); krilla-svg's manifest enables usvg's default features and krilla's `simple-text`, which cannot be turned off from here. krilla's `pdf` feature (hayro-write, hayro-syntax) adds 513,403 bytes (9,639,100; gzip 2,762,391, +5.9 %). Trimming (an upstream krilla-svg option without usvg's system-font support and filters, `wasm-opt`, the name section) belongs to the Phase 4 binary-size work.

Settled in Phase 2 round 2 (01.12.2026), the columnar channel for data-driven tables:

- **Format:** three buffers per document, shared by all its data tables: `text` (every text cell concatenated as UTF-8, written with one `TextEncoder.encodeInto`; a second call only when the text is not ASCII and the first buffer of one byte per code unit is full), `ends` (one little-endian `u32` per text cell: its end in UTF-16 code units, so the encoder never measures UTF-8) and `values` (one little-endian `f64` per number cell: integer minor units, NaN for an empty cell). The JSON keeps the structure: `rows` per table, a `{ at, len }` range per column into `ends` or `values`, and `channel: { text, ends, values }` with the buffers' asset indices. Columns are written one after another, so a cell starts where the previous one ends.
- **Transport:** the buffers are ordinary assets of the existing side channel (after the images), so neither binding changed: napi copies them on the synchronous and the asynchronous path, WASM copies them into linear memory. Typed arrays cross as byte views; the encoder writes through `DataView` on a big-endian host, which no supported platform is.
- **Decoding:** `decode` checks the ranges against the buffer sizes and counts rows and cells against `maxNodes` before anything is allocated; `assets::load` then moves the three buffers out of the asset list without copying (`String::from_utf8` takes the text buffer), validates the UTF-8 once, converts all UTF-16 ends to byte offsets in one pass (a plain copy for ASCII text) and checks every value (NaN or a safe integer). Cells are then read in place: text cells as `&str` slices, values with `f64::from_le_bytes`; nothing is allocated per cell until layout shapes the text. An end inside a character (two lone surrogates of neighbouring cells merged by the join) is `INVALID_DOCUMENT` at `channel.ends`; the encoder prevents it by repairing malformed cells with `toWellFormed()` (U+FFFD keeps the cell's UTF-16 length) after an `isWellFormed()` check.
- **One layout:** styling and the box tree build the same table box as for element tables directly from the columns: no intermediate row and cell IR nodes. Body rows that differ only in their index share their computed styles (one set per combination of `first:`, `last:`, `odd:` and `even:`).
- **Measured (indicative, shared laptop, 01.12.2026):** S4 (10,000 rows, five columns, 200 pages) takes 588 ms warm on Bun and 669 ms on Node.js natively, against 1,382 ms and 1,673 ms for pdfmake and 119 s for one React-PDF render; peak RSS 545/401 MiB (pdfmake 1.3 GiB, React-PDF 2.9 GiB), JS heap 29/46 MiB (pdfmake 524/919 MiB). The S12-style statement (24,000 rows, running totals, 500 pages) takes 1.5 s (Bun) and 1.8 s (Node.js) at about 1 GiB peak RSS. A render profile of the 10,000-row corpus document: decoding with the channel 0.3 ms, styling 7 ms, building the box tree with shaping about 225 ms, sizing about 95 ms, writing the PDF about 115 ms. The channel is a negligible share; the per-cell cost is shaping and the box tree, as for element tables. Peak RSS (about 40 KiB per five-column row) comes from the box tree (a `BoxNode` is 1,352 bytes), styles and shaped text kept for the whole document, which the Phase 4 allocation audit should address.

**WASI check (option A), 01.12.2026.** napi-rs's threadless `wasm32-wasip1` build of `rentnerpdf-napi` (napi 3.16.3, `@napi-rs/cli` 3.11.1, `@napi-rs/wasm-runtime` 1.2.7, emnapi 2.0.0-beta.5) against the wasm-bindgen build, both from commit `de9e2fc`, on Windows x64 with Node.js 25.8.2, Bun 1.4.5 and a local `workerd` 1.20260730.1 through Miniflare (no credentials). Timings are medians of paired, interleaved runs pinned to the performance cores of a shared laptop and indicative only.

| Criterion                                          | wasm-bindgen (option B)                                             | napi-rs WASI (option A)                                                                                                                                      |
| -------------------------------------------------- | ------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `.wasm`, both stripped the same way (gzip)         | 4,861,380 B (1,428 KiB)                                             | 5,037,810 B (1,490 KiB), +3.6 % raw, +4.4 % compressed                                                                                                       |
| JavaScript glue, bundled and minified (gzip)       | 5.5 KB (1.6 KiB), no dependencies                                   | 267 KB (63.5 KiB): emnapi core and runtime, wasm-util WASI shim, wasi-threads                                                                                |
| Linear memory after creating an engine             | 3.4 MiB                                                             | 67.4 MiB by default (64 MB WASI stack); 7.5 MiB with a 1 MiB stack                                                                                           |
| Startup, compile to engine with 4 fonts: Node, Bun | 21–22 ms, 47–50 ms                                                  | 79–84 ms, 74–76 ms                                                                                                                                           |
| Engine creation in `workerd`                       | 10 ms                                                               | 22 ms                                                                                                                                                        |
| Warm renders (hello, contract)                     | baseline                                                            | about +0.1 ms per call; no difference on a 120-page document                                                                                                 |
| Correctness                                        | identical PDF bytes in Node.js, Bun and `workerd`; same error codes | identical                                                                                                                                                    |
| Cloudflare Workers                                 | runs without compatibility flags                                    | needs `nodejs_compat` (`Buffer` results); 64 MiB of the 128 MB isolate unless tuned                                                                          |
| Other                                              | –                                                                   | `render()` works but runs on the JS thread; Bun's `node:wasi` breaks the automatic CommonJS fallback loader; emnapi v2 is a beta with mismatched peer ranges |

**Recommendation (WASI check):** keep option B. Option A is functionally equivalent and would save one binding crate of about 200 lines, but it is larger, starts 2–4 times slower outside Workers, needs `nodejs_compat` and memory tuning on Workers and brings four to six runtime packages, two of them beta, against the zero-dependency principle. Revisit it when emnapi v2 is stable, napi-rs offers a Workers path without `nodejs_compat` and `Buffer`, and the wasm-bindgen crate's API grows substantially. The measurement scripts and raw results stay outside the repository.
