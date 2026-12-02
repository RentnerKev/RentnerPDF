# 10 – Roadmap to 1.0.0

Status: **Accepted (30.11.2026)**, revised for React/Tailwind DX and the publication gate. Phases are ordered by dependency and risk, not by calendar. Durations depend on available capacity and are deliberately not promised; every phase has exit criteria instead. Version labels (`0.1.0`, …) mark milestones; whether a milestone is published is a separate maintainer decision.

Guiding rules:

- **Publication gate.** No public npm (or crates.io) publication – including `0.0.x` bootstrap packages and Trusted Publisher setup – without the maintainer's explicit approval for that specific publication. Until then, distribution is verified with tarballs, dry runs and a local registry.
- **Risk first.** The hardest unknowns (pagination model, text stack, transfer cost, React integration, distribution of 10 packages) are attacked in Phase 0 with throwaway spikes before any public API is fixed.
- **DX from day one.** JSX and `className` are the primary API from Phase 1, not a later layer; the React integration and full Tailwind tooling follow in Phase 3.
- **Architecture for standards from day one.** Semantic roles, alt text, language tags and embedded-font-only output are part of the IR from Phase 1, even though PDF/UA and PDF/A output arrive later. Retrofitting them would be expensive.
- **Benchmarks from day one.** The harness exists before the first optimization, so every phase can show measured progress (and regressions).

## Phase 0 – Foundations and decision spikes

Deliverables:

- Repository skeleton per [04 – Architecture](04-architecture.md#d-05--repository-layout), CI baseline (lint, format, tests), autofix.ci, security workflows.
- Distribution proof **without public publication:** a trivial native function built for all 8 targets plus WASM (6 targets since 01.12.2026: the darwin targets were dropped and macOS uses the WebAssembly backend); packed tarballs installed with npm, pnpm, Yarn and Bun on each OS from a local registry and run with Node.js and Bun; `npm publish --dry-run` for every package; the OIDC release workflow tested up to, but not including, the publish step. Implemented in `.github/workflows/platforms.yml`: the local registry is a small TypeScript server (`.github/scripts/ci/local-registry.ts`) instead of Verdaccio, because GitHub offers no service containers on Windows runners and it adds no dependency. Locally: `bun run pack:packages && bun run pack:consumer`. Bootstrapping the real npm packages and Trusted Publishers waits for explicit approval.
- Spike A – **Pagination model:** flow + table fragmentation with continuation state, Taffy integration for flex/grid inside the custom tree.
- Spike B – **Text stack:** compare the candidate stacks from [03 – Technology](03-technology.md#d-04--text-layout-stack) on shaping correctness, line breaking, hyphenation hooks, binary size and speed.
- Spike C – **Boundary transfer:** JSON, JSON + columnar data channel, compact binary IR, plus MessagePack and direct N-API conversion as references; 1k/100k-node documents and S2/S4/S8/S12-like inputs, native and WASM, end to end (see [04](04-architecture.md#d-06--bindings-and-boundary-transfer)).
- Spike E – **React integration:** own JSX runtime vs element walker vs `react-dom/static` markup (custom reconciler as reference if time permits): overhead, JS heap, hooks/context/`use()`/Suspense correctness, markup details (see [05](05-api.md#d-09--react-integration)).
- Spike F – **`className` and Tailwind tooling:** parser prototype for a representative utility set (spacing, sizing, flex/grid, colors incl. `oklch()`, typography, arbitrary values, variants), `themeFromCss()` on a real Tailwind v4 theme, IntelliSense with `@rentnerkev/pdf/tailwind.css` in a Bun-only project and in a TanStack Start project, `tailwind-merge` v3 compatibility tests.
- Spike D – **PDF backend capability check:** produce PDF/A-3b with an embedded XML attachment, a tagged PDF/UA-1 document, subset fonts and an SVG through the chosen writer; validate with veraPDF. Measure peak memory for 100/1,000/5,000 pages, verify that krilla compiles and runs on `wasm32-unknown-unknown`, and select the pinned krilla revision (until 0.9 is released).
- Benchmark harness with S1/S2 for two competitor libraries.

Exit: all D-xx decisions in [README](README.md#decision-register) are Accepted or explicitly deferred; spike code is deleted or promoted deliberately.

Status (30.11.2026): repository skeleton, CI, security workflows and the distribution proof are done; all six spikes are merged and the decision gate is passed (every D-xx is Accepted). The spike code was deleted; the reports in [`spikes/`](spikes/) link to commit `0ce7af5`, where it can still be reproduced. The benchmark harness in [`benchmarks/`](../../benchmarks/README.md) runs S1/S2 against React-PDF and pdfmake with the correctness gate; RentnerPDF joins it as an adapter in Phase 1. With it, all Phase 0 deliverables are done.

## Phase 1 – `0.1.0` "Boxes, text and the authoring API"

- IR v0 with semantic fields (role, alt, lang) already present.
- Own JSX runtime (lazy elements) and factories; core components (`Document`, `Page`, `View`, `Text`, `Image`).
- `className` core subset (spacing, sizing, flex, grid basics, colors, typography, arbitrary values, last-class-wins) with the built-in Tailwind default theme; typed `style` objects; units; block and flex layout, basic grid.
- Paragraphs: shaping, greedy line breaking, alignment, font families/weights/styles, kerning/ligatures.
- Multi-page flow with automatic page breaks, page sizes, margins, explicit breaks.
- Font loading from bytes (TTF/OTF/TTC), subsetting via the PDF backend, default font.
- Node/Bun native for all targets, WASM build, `render()` / `renderSync()`; the one-day check of napi-rs's threadless WASI target on Cloudflare Workers moves here from Phase 0 (D-06).
- Spike follow-ups: the pagination property tests (generators and invariants, Spike A) become part of the layout code; a separate test workspace runs `parley_engine` as a differential oracle against our text pipeline (Spike B).
- Benchmarks S1–S3 published internally.

Exit: invoice-like documents without tables render correctly; visual and snapshot suites green on all platforms; determinism check green.

Status (01.12.2026): **complete.** The exit criteria pass on `main` at `d586e56` (CI, `Rendering` on Linux and Windows, `Platforms`). A corpus of five documents written in JSX (among them an invoice-like DIN 5008 letter without tables, with a logo, and a page with JPEG, PNG, GIF and WebP images) runs through display-list snapshots, a visual regression suite with hayro and determinism tests on Linux and Windows, and a cross-platform comparison of the rendered bytes (`Rendering` workflow, [08 – Testing](08-testing.md#implementation-phase-1-step-5b)); the WebAssembly parity test requires the same bytes from the native and the WASM backend for every corpus document. Images, `PageBreak`/`Keep` and the TypeScript WASM backend with the WASI check landed in the same step. Benchmark S3 runs for all three libraries, without page numbers until D-10. Open: the PDFium cross-check (D-15 follow-up).

## Phase 2 – `0.2.0` "Business documents"

- Tables: column sizing (fixed, fr, auto), multi-page with repeated header/footer rows, row splitting rules, col/row spans, zebra styles.
- Business-document paging features: per-page table footers, running subtotals and carried-forward rows ("Übertrag"), wrap diagnostics in `renderDetailed()`.
- Header/footer, page templates (first/odd/even/last), `pageNumber`/`totalPages`/`marker`.
- Images: JPEG passthrough, PNG (alpha), WebP, GIF (first frame); fit modes; caching.
- SVG, links, internal anchors, bookmarks/outline, document metadata.
- Letterhead/stationery: use a page of an existing PDF as page background (krilla's `pdf` feature embeds existing pages). Common in German business correspondence; evaluate effort here.
- Keep-together, keep-with-next, widows/orphans, break-before/after.

Exit: invoice, report and 10k-row table corpus pass; S4/S5 benchmarks run against all competitors.

Status (01.12.2026): **complete.** The exit criteria pass on `main` at `64cb5a6`: CI, `Rendering` (Linux and Windows) and `Platforms` are green; the corpus covers the DIN 5008 invoice letter, the account statement with running totals, the report with page templates and the 10,000-row data table; S4 and S5 run against React-PDF and pdfmake (S12 only RentnerPDF supports). Follow-ups: S2 can now include "Page x of y" in all libraries, and the corpus invoice could use a real `Table` for its items (both done in Phase 3 round 2).

Phase 2 runs in two rounds: round 1 is graphics and navigation plus tables (two parallel branches), round 2 page templates, placeholders, wrap diagnostics and data-driven tables (two parallel branches).

Status (01.12.2026), round 1, tables: element-based `Table`/`Row`/`Cell` from JSX and factories to the PDF. Column sizing (fixed, percentage, `fr`, `auto` from min/max-content), column and row spans, cell padding, borders and backgrounds from `className`, zebra rows with `odd:`/`even:` counted per section, vertical alignment (`align-*`), header and footer rows repeated on every page (or once), rows kept atomic with keep and forced breaks between them, rows taller than a page forced with a diagnostic, and running totals with carried-forward and brought-forward rows from integer `value` cells and a number format that the data-driven `columns` of round 2 reuse. Table splits record wrap diagnostics in the internal model. Tests: scenario and property tests (every body row once and in order, header on every table page, carried-forward equals the running sum, brought-forward equals the previous carried-forward), a table corpus document with snapshots and visual baselines, and S2 for all three libraries (without "Page x of y" until placeholders). Open for round 2: `renderDetailed()` diagnostics, page templates and placeholders (`pageNumber`/`totalPages`), data-driven tables with the columnar channel and S4; later: collapsing borders, splitting rows taller than a page, baseline alignment of cells.

Status (01.12.2026), round 1, graphics and navigation: done in a second branch, merged after tables; details in [05 – API](05-api.md) and [04 – Architecture](04-architecture.md#d-03--layout-and-pagination-model):

- **SVG:** `Svg` component and IR node, drawn as vectors with krilla-svg at the laid-out size; `preserveAspectRatio` and `object-*` fitting; text in the engine's fonts; no external loading; `<use>` expansion and embedded raster images within the limits (`max_svg_elements`, `max_image_pixels`).
- **Links and navigation:** `Link` (internal `#id`, `http`/`https`/`mailto`/`tel`), `id` anchors as named destinations, `Anchor`, the outline from heading roles plus `bookmark`, and the remaining `Document` metadata (`creator`, opt-in `creationDate`).
- **Images:** JPEG passthrough verified byte for byte, PNG alpha, WebP and GIF (first frame) as in Phase 1; fit modes and positions also for SVGs; the pixel limit is checked on the header before krilla decodes; the engine-scoped, content-addressed image cache moved forward from Phase 4 (`cache.imageBytesMax`).
- **Letterhead:** implemented, not only evaluated: `Page letterhead={{ src, page }}` embeds a page of an existing PDF through krilla's `pdf` feature (hayro-write, Apache-2.0 OR MIT, +5.9 % WASM gzip, deterministic). Different stationery for first and following pages comes with the page templates of round 2. Embedded pages are not allowed in PDF/A; Phase 5 has to reject or flatten them when a standard is selected.
- **Quality and benchmarks:** corpus documents `graphics` and `navigation` in the snapshot, visual, determinism and WebAssembly parity suites (links and bookmarks in the snapshots); S5 (50 JPEGs + 20 alpha PNGs) runs for React-PDF, pdfmake and RentnerPDF with an image count in the correctness gate.

Moved on from round 1: inline links inside paragraphs (need `Span`), link alt text and structure for tagged PDF (Phase 5), the WASM size growth from krilla-svg (+45 % gzip; trimming in Phase 4), and a generated list of the Rust crates compiled into the binaries for the third-party notices.

Status (01.12.2026), round 2, page templates, placeholders and diagnostics; details in [05 – API](05-api.md) and [04 – Architecture](04-architecture.md#d-03--layout-and-pagination-model):

- **Headers, footers and page templates:** `Page` `header`/`footer` and the variants `first`, `odd`, `even` and `last` (header, footer, letterhead, `null` removes), so first and following pages get different stationery; every `Page` is a section with optional `numbering` (restart, Roman and alphabetic formats) and PDF page labels.
- **Placeholders (D-10):** `PageNumber`, `TotalPages` (document or section) and `Marker` (running headers with `first`, `last`, `start`, `firstExcept`, set by `marker` on texts and views) evaluated in Rust after pagination, in headers, footers and the content, as real text; headers whose values change their height and content texts get the bounded re-run.
- **Wrap diagnostics:** `renderDetailed()` returns them (Rust `RenderOutput.diagnostics`, napi, WASM, TypeScript with JSX source locations).
- **Quality and benchmarks:** scenario tests, property invariants for variants, page numbers, counts and markers (5,000 cases locally), Rust behaviour and TypeScript tests, the corpus document `page-templates` in the snapshot, visual, determinism and WebAssembly parity suites; S3 prints "Page x of y" in all three libraries again.

Moved on from round 2: page-number cross references ("see page 12") and per-page JavaScript callbacks (D-10 keeps them out), `Section` as a separate component (a `Page` template already is a section), "Page x of y" in S2 (back once the data-table work in parallel has landed), markers on tables and images (wrap them in a `View`), and mirrored margins for odd and even pages.

Status (01.12.2026), round 2, data-driven tables: done in their own branch, next to page templates and placeholders; details in [05 – API](05-api.md#data-driven-tables-phase-2-round-2) and [04 – Architecture](04-architecture.md#d-06--bindings-and-boundary-transfer):

- **API:** `<Table data columns>` and `table({ data, columns })` with columns typed by `satisfies TableColumn<Row>[]` (`key`, `header`, `width`, `align`, `className`, and `format`/`sum` for number columns in minor units), `rowClassName` for zebra rows, `headerClassName`, a `footer` with the grand totals, and the element tables' `cellClassName`, repeated header, running totals and carried-forward rows.
- **Columnar channel (D-06):** text cells as one UTF-8 buffer with UTF-16 end offsets, minor units in one `Float64Array`, referenced from the JSON as `{ at, len }` and sent as assets through both bindings; decoded in Rust without per-cell allocations, validated against the limits; malformed UTF-16 is repaired in the encoder. The data path builds the element tables' table box directly, so layout, fragmentation and totals are shared.
- **Quality:** Rust behaviour tests (decoding, offsets, malformed channels, limits, warnings), a property test that compares random data tables with the equivalent element tables page fragment by page fragment (plus the table invariants), TS tests for the encoder and the component (byte-identical PDFs to the element table), the 10,000-row corpus document `data-table` (193 pages) in the snapshot, visual (selected pages plus a hash of all pages), determinism and WebAssembly parity suites.
- **Benchmarks:** S4 (10,000 rows, repeated header, zebra rows; 200 pages in every library) runs for React-PDF, pdfmake and RentnerPDF with the correctness gate: on the development laptop 0.59 s warm on Bun (pdfmake 1.38 s, React-PDF 119 s for one render) at a third of pdfmake's peak RSS and a twentieth of its JS heap (numbers in [04 – Architecture](04-architecture.md#d-06--bindings-and-boundary-transfer)). An S12-style statement (24,000 rows with running totals, 500 pages) runs for RentnerPDF only (1.5 s); the other libraries have no running totals.

Moved on from the data tables: custom cell components and element rows next to data rows, the React path (Phase 3), and a cache of shaped runs (Phase 4: shaping and the box tree dominate a 10,000-row render, and the box tree's memory per cell dominates peak RSS).

## Phase 3 – `0.3.0` "React and Tailwind developer experience"

- React integration per Spike E (`@rentnerkev/pdf/react`, `renderToPdf`, hooks, context, `use()`/Suspense), with the same component names and prop types as the own runtime.
- Own runtime: async components, `createContext`/`useContext`, dev runtime with source locations.
- Full `className` coverage per support matrix: variants (`first:`, `last:`, `odd:`, `even:`, `rtl:`, `print:`), modifiers (opacity, important, negative), arbitrary properties, print utilities, warnings/strict mode.
- Themes and tokens (D-22): `themeFromCss()`/`themeFromCssFile()`, JS overrides, `--rentner-*` tokens; `@rentnerkev/pdf/tailwind.css` for IntelliSense; `@rentnerkev/pdf/tailwind-merge` config.
- Framework integration (D-23): recipes for Node, Bun, TanStack Start, Next.js; consumer tests in a temporary copy of the TanstackDummy reference project; Vite plugin only if needed.
- Error codes with node paths, JSX source locations and React component stacks.
- `docs/usage.md`, first recipes, playground alpha (WASM).

Exit: a React developer builds a DIN 5008 invoice in an existing TanStack Start project from the docs alone, with IntelliSense, `cn()` and shared tokens working; migration notes from React-PDF exist; S14 shows the React-path overhead.

Status (01.12.2026): **complete.** The exit test ran in a temporary copy of the TanstackDummy project using only the public docs: a DIN 5008 invoice route with `@rentnerkev/pdf/react`, an items `Table` with totals, "Seite x von y", the app's `cn()` and Tailwind tokens via `themeFromCssFile`, IntelliSense with `@rentnerkev/pdf/tailwind.css` and the `rentnerPdf()` Vite plugin built and served the PDF; the docs gaps it found were fixed in PR #34. The React-PDF migration notes and the S14 numbers exist.

Status (01.12.2026), round 1 – Tailwind tooling and themes (D-08, D-22): app themes from CSS (`themeFromCss()`, `themeFromCssFile()` in `@rentnerkev/pdf/node`) with `@theme` options, `:root`, configurable scopes (default `.rentner-pdf`), `initial` resets, `var()`/`--theme()` fallbacks and `@media print`; JS overrides and `rootFontSize` in `createEngine()`; `INVALID_THEME` warnings in `engine.themeWarnings`; both bindings pass themes. `@rentnerkev/pdf/tailwind.css` (the file the engine compiles into its default theme) and `@rentnerkev/pdf/tailwind-merge` ship. Every class Tailwind CSS IntelliSense suggests for Tailwind 4.3.5 is classified (none unknown), and the [support matrix](../tailwind-support.md) is generated from the tables with a drift check in `cargo test`; it marks the utilities that are parsed but not yet rendered (rounded corners, opacity, text decoration, white space, numeric variants, text overflow). IntelliSense is verified in a Bun-only project and a TanStack Start copy (`bun run intellisense:check`). The corpus gained a document with app tokens and `--rentner-*` tokens. Round 2 (with the React integration from the parallel round): framework recipes, TanStack Start consumer tests, `docs/usage.md`, playground alpha; rendering for the parsed-only utilities follows by priority.

Status (01.12.2026), round 1, React integration (D-09); details in [05 – API](05-api.md#react-components):

- **`@rentnerkev/pdf/react`:** the own runtime's components with the same names and props (`ReactNode` as node type, checked by a type test), `renderToPdf` and `renderToPdfDetailed` with `react-dom/static` (`prerender`, else `prerenderToNodeStream`), every React error as a rejection with `componentStack`, `timeoutMs` and `signal` (`ABORTED`), explicit prop serialization into the `rpdf-*` markup and a per-render registry for images, SVGs, letterheads and the columnar channel of data tables. `react` and `react-dom` are optional peers; the main package keeps zero dependencies.
- **Rust `markup` module:** a strict parser for the dialect with tolerant comments, `INCOMPLETE_RENDER` for React's error and pending boundaries, the own runtime's tree rules and the JSON path's validation and limits, so both inputs give the same IR; napi and WASM entry points next to the IR ones; owner stacks of React's development build for engine errors at an IR path; fuzzing per [07 – Security](07-security.md#supply-chain).
- **Quality:** React tests for hooks, context, `use()`/Suspense and every failure path, byte-identical PDFs for an invoice written once for both paths and for every corpus document through React (also on WebAssembly for the invoice), and a CI matrix over React 19.0.0, the latest release and the canary channel with React's development and production builds and a Node.js smoke test.
- **S14** in [`benchmarks/`](../../benchmarks/README.md): S2, S4 and S12 through the factories, the own JSX runtime and React, with byte-identical output. On the development laptop (indicative, paired runs on the performance cores), a complete S2 invoice PDF takes 3.2 ms from factories on Node.js (2.9 ms on Bun); the own JSX runtime adds 0.03 ms (0.11 ms) and React 0.40 ms (0.38 ms), about 12 %. React's first render in a fresh process takes 13–20 ms, and one S2 render needs about 0.7 MiB of V8 heap against 0.25 MiB from factories. For the data tables of S4 and S12 the path is lost in the engine's 0.6–2 s: paired runs show no systematic difference, and separate-process medians vary by up to 40 % on this machine.

Moved to round 2: framework recipes (Node, Bun, TanStack Start, Next.js) and the decision on the Vite plugin (D-23), consumer tests in a copy of TanStack Dummy (Node, Bun, Cloudflare presets), `docs/usage.md` and migration notes from React-PDF, the WASM playground, and the S13 event-loop measurement for React renders.

Status (01.12.2026), round 2 – usage docs, migration notes and playground alpha (the framework recipes, consumer tests and D-23 run in a parallel branch):

- **[Usage guide](../usage.md):** installation from packed tarballs (verified with npm and Bun), both JSX paths and the factories, the engine options and backends, every component, `className`/`style`/themes, element and data tables, page templates and placeholders, assets and links, errors, warnings, `strict`, wrap diagnostics, limits and performance tips. Every TypeScript block is a region of a file in `web/src/tests/docs/`: `bun run typecheck` checks them, `bun run test` renders them and fails when the guide drifts (`bun run docs:snippets` copies the regions into the guides).
- **[Migrating from React-PDF](../migrating-from-react-pdf.md):** output differences (block layout, CSS units, line height, fonts, bytes instead of paths), component, style, font, `fixed`/`render`, break and render-function mappings, what has no equivalent yet, and the S2 invoice side by side (the React-PDF version checked by hand with React-PDF 4.9.2, the RentnerPDF version rendered by the tests on one page without warnings).
- **Playground alpha** (`web/playground`, `bun run playground:dev` with rebuilds on changes, `bun run playground:build` for a static build): a local React app built with Bun's bundler; a TSX editor with four examples (invoice, report, data table, factories), the document transpiled by the local Bun server (`Bun.Transpiler`) and rendered in the browser by the WebAssembly engine, a PDF preview from a blob URL, and the render's warnings, wrap diagnostics, errors with component stacks, page count and time. An import map gives the editor's code and the app one shared `@rentnerkev/pdf` instance. Tests build it into a temporary directory and render through the built browser bundle. It is never deployed.
- **Browser bundles:** the native loader creates its `require` on first use, so a browser bundle of the main entry loads (Bun's bundler replaces `node:` modules with empty ones) and renders with `backend: 'wasm'`.

Moved on from round 2: `browser`/`workerd` conditional exports of the main package (the playground bundles the source entry), an in-browser transpiler (static hosting of the playground, which also needs the maintainer's approval), editor highlighting and completion, JSX source locations in the playground, rendering in a Web Worker, `@rentnerkev/pdf/react` in the playground, and checking the exit criterion end to end once the recipes have landed.

Status (01.12.2026), round 2 – framework integration (D-23), in a branch parallel to the docs; decision and evidence in [05 – API](05-api.md#d-23--integration-into-existing-projects):

- **Recipes** in [`docs/recipes`](../recipes/README.md): Node.js (`node:http`, Express, Fastify, Hono) and `Bun.serve` with the own JSX runtime, TanStack Start (server route, server function, React components, shared `cn()`, app tokens via `themeFromCssFile()` or a build-time `?raw` import, IntelliSense), Next.js (`serverExternalPackages`, own JSX runtime in App Router route handlers, React with hooks in Pages Router API routes), and the current status of Cloudflare Workers.
- **`@rentnerkev/pdf/vite` (option B):** Nitro inlines the engine by default and the built server cannot read its fonts; `rentnerPdf()` keeps `@rentnerkev/pdf`, `react` and `react-dom` external through Nitro's `traceDeps` (React too, or hooks fail on two React copies) and fails client builds that import the engine (`client: 'allow'` permits WebAssembly rendering in the browser, as in the playground).
- **Package fixes found by the consumer checks:** literal font URLs and platform `require`s, so Next.js output tracing and Nitro copy fonts and binaries; `PdfBytes` (`Uint8Array<ArrayBuffer>`) as the render result type, so `new Response(pdf)` type-checks with TypeScript 7.
- **Consumer checks:** a TanStack Start fixture of our own (`.github/fixtures/tanstack-start`) in the `Platforms` workflow on Linux and Windows: the packed tarballs from the local registry, type check, Nitro `node-server` and `bun` presets with each output run away from the project, the client bundle free of engine code, and `vite dev` (`bun run pack:framework` locally). Locally only: a TanstackDummy copy (`bun` preset and `vite dev`; its server imports Bun-only modules, so the Node.js preset does not apply), Next.js 16.4.6 (`next dev`, standalone output), and the Node.js and Bun recipes.
- **Phase 2 follow-ups:** the corpus invoice lists its items in a `Table` with amounts in minor units (snapshot and visual baseline refreshed), and S2 prints "Page x of y" in all three libraries.

Moved on from the framework round: the `workerd` entry for Cloudflare Workers and edge presets (WASM glue imported statically, fonts and module from Worker imports, a Miniflare check), a Next.js fixture in CI, reading the app theme at build time through the Vite plugin, and proposing `@rentnerkev/pdf` for Nitro's and Next.js' built-in lists of external packages once it is on npm.

## Phase 4 – `0.4.0` "Performance"

- Engine-scoped caches (fonts, shaped runs, styles; the image cache landed in Phase 2), engine thread pool, `renderMany()`, `renderToStream()`.
- Resource limits and cancellation (D-14).
- Profiling pass on all scenarios with focus on S8 (mass generation), S12 (large business document), S13 (event-loop blocking) and peak RAM; allocation audit; binary-size work.
- Browser preview helpers as candidates: `usePdf()` hook / preview component on the WASM build in a Web Worker; watch-mode dev preview.
- First public benchmark report (06), CI budgets (D-13). Publishing the report is independent of npm releases.

Exit: public, reproducible benchmark page; budgets enforced in CI.

Status (01.12.2026), round 1 – engine API and concurrency (D-11, D-14, [concurrency model](04-architecture.md#concurrency-model)); API details in [05 – API](05-api.md#engine-api), limits in [07 – Security](07-security.md#d-14--resource-limits):

- **Engine threads:** `threads` (`'auto'` = one per core) sizes the native engine's render threads (at most that many documents at once, the rest wait in order) and a rayon pool on which each render shapes its paragraphs before layout, with results set in document order: byte-identical output for every thread count. Node-API renders no longer use the libuv pool and turn panics into `INTERNAL` errors. Indicative (12-thread laptop, release): a 10,000-row table 471 → 367 ms, a 3,000-paragraph report 181 → 112 ms; 200 invoices through `renderMany` about 2,300 documents per second against about 800 on one thread.
- **Caches:** an engine-scoped, sharded shaped-run cache (`cache.shapedRunsMax`, default 16,384, `0` disables) keyed by everything harfrust reads, admitted on a run's second occurrence; fonts, the theme, parsed class strings and decoded images were engine-scoped already. Its gain is small (3–7 % single-threaded where runs repeat, none on many threads), as shaping is a small part of a paragraph's cost; cold, warm, disabled and thrashing caches render the same bytes (tested).
- **`renderMany()` and `renderToStream()`** on both backends (WebAssembly one document at a time): results in input order, the input read only when one of `concurrency` slots is free, per-document errors or `stopOnError`, cancellation of the documents in progress on `break`, errors and the batch `signal`; streams hand out the finished PDF in 64 KiB chunks.
- **Cancellation:** `signal` on every render rejects at once with the new Rust error code `ABORTED`, and the engine stops at its next page or paragraph (also during parallel shaping and while queued); the React path's `signal` and `timeoutMs` now cover the engine too. `engine.stats()` reports cache numbers and renders active and queued.
- **Limits (D-14):** `createEngine({ limits })` with every Rust limit, `limits: 'unlimited'`, two new limits (`maxTextBytes` per paragraph, `maxFontBytes` per font file), each document checked on its own, also in batches.
- **Tests:** Rust behaviour tests for thread counts and cache states (determinism), cancellation, render threads and limits; TypeScript tests for batch order, backpressure, errors and cancellation, streams, signals, options and a short S9-style check (parallel renders identical, bounded by the threads, event loop responsive).

Status (01.12.2026), round 2 – browser preview; API in [05 – API](05-api.md#browser-preview-phase-4-round-2):

- **`@rentnerkev/pdf/worker`:** `createWorkerEngine({ worker, …engine options })` on the page and `serveRenderWorker()` in a Web Worker: `render`/`renderDetailed` with the familiar results, components evaluated and the IR encoded on the page, the IR and the PDF transferred (the caller's image and font bytes copied), errors as `RentnerPdfError`s with code, IR path and JSX source, one render at a time in the worker; an aborted `signal` rejects at once and a waiting render never reaches the worker; `terminate()`.
- **`usePdf()` and `<PdfPreview>`** in `@rentnerkev/pdf/react`: render on content changes (not element identity), `debounceMs` (200 ms), stale renders aborted through the signal, the previous PDF kept while a newer one renders or fails, object URLs revoked; `engine` may be a function, so server rendering never creates a worker.
- **Playground:** renders with `usePdf` in the worker engine; one Bun build with code splitting shares the package and React between the app, the worker and the editor's documents. A 30,000-row table (732 pages, 1.2 s) blocks the page for about 100 ms instead of the whole render.
- **Tests:** the protocol with a fake worker (order, cancellation of waiting and running renders, error mapping, transfer, failing workers, terminate), the real WebAssembly engine over a `MessageChannel` (byte-identical to `createEngine({ backend: 'wasm' })`) and in a Bun `Worker` (the event loop keeps ticking during a large render), the hook's render lifecycle and document comparison, the browser bundle of the subpath without React or the native addon, the built playground worker, and a WebAssembly consumer smoke of the packed package.
- **Watch-mode dev preview, evaluated:** `bun run playground:dev` already rebuilds on changes to the playground, the package and the WebAssembly engine, and scripts re-render with `bun --watch` or `node --watch`; nothing was added.

Moved on from round 2: React-component documents in the worker engine (`react-dom/static` on the page plus the owner-stack lookup across the worker), interrupting a running render in the worker (needs `SharedArrayBuffer` and cross-origin isolation), automatic page reloads in `playground:dev` (a dev-only reload channel in the build and the server; reloading by hand works), a watch preview of an app's own document files (needs the `browser` export condition and a dev-server integration), and the bundler integration of the WebAssembly glue and fonts for browser builds (the `browser` conditional exports moved on in Phase 3).

Moved on from round 1: krilla's `rayon` feature (parallel page-stream compression, image encoding and embedded PDFs) once krilla's deferred jobs catch panics (an upstream change), parallel font subsetting (sequential inside krilla), parallel decoding of distinct images within a render, caching whole shaped paragraphs (analysis and line metrics dominate a paragraph's cost; for the profiling pass), true incremental streaming (post-1.0), `registerFont`, `Disposable` and `RenderOptions` beyond `signal` (Phase 5), and the S8/S9/S13 numbers through the benchmark suite (parallel branch).

Status (01.12.2026), round 2 – binary size ([measurements](04-architecture.md#d-06--bindings-and-boundary-transfer), "Size, Phase 4"):

- **Release profile:** fat LTO and one codegen unit for every release build, symbols stripped from the native addons, `panic = "unwind"` kept (Node-API and the render threads catch panics). The Windows x64 addon shrinks from 11,666,432 to 10,295,808 bytes (gzip 4,560,216 → 4,251,286), the Linux x64 glibc addon from 14,282,040 to 9,343,256 (gzip 5,393,908 → 4,231,502); renders are about 5 % faster.
- **WebAssembly:** LTO now reaches the module (`rentnerpdf-wasm` is a `cdylib` only), and release builds drop the name and producers sections; the release packaging builds it with `bun run build:wasm`. 10,299,557 → 7,816,084 bytes (gzip 2,944,895 → 2,612,938, brotli 1,944,786 → 1,813,857), also about 5 % faster. `opt-level = "s"`/`"z"` and binaryen's `wasm-opt` were measured and not adopted (slower on V8 or JavaScriptCore; `wasm-opt` grows the compressed module).

Moved on from round 2: krilla-svg without krilla's `simple-text` and usvg's system-font features, one read-fonts/skrifa version across krilla, subsetter and harfrust (upstream), the allocator choice (profiling pass), and tighter size budgets from these numbers (performance budgets branch).

Status (01.12.2026), round 1 – benchmark infrastructure, budgets and a preliminary report (D-12, D-13); details in [06 – Performance](06-performance.md) and the [harness README](../../benchmarks/README.md):

- **Scenarios:** S8 (batches of 1,000 and 10,000 distinct invoices at 1–16 workers; `worker_threads` pools for React-PDF, pdfmake and the WebAssembly engine, concurrent `render()` calls on the native engine), S9 (N = 1, 4, 16, 64 renders in flight), S10 (the variant `rentnerpdf-wasm` on every scenario, with its linear memory), S11 (5,000 pages) and S13 (`node:http` and `Bun.serve` with a `/health` probe, timer drift and `monitorEventLoopDelay`; the React path too, moved here from Phase 3). Every output passes the correctness gate (S8: every PDF a cheap check, the first and last of each batch the full gate); on Linux the harness stops a child at three quarters of the machine's memory.
- **Budgets (D-13):** `benchmarks/budgets.json` with sizes, peak RSS and render heap of S2/S12, absolute S13 event-loop bounds, the S14 React overhead and time ratios against pdfmake, checked by the `Performance` workflow on Linux and Windows. Baselines and tolerances come from 8 Linux and 6 Windows runs of 3 repeats each, before and after the engine thread pool; absolute times are not budgeted, since they moved by up to 60 % between hosted runners. A regression passes only with the `performance-regression-accepted` label and a justification line per budget in the PR body; loosening `budgets.json` needs the same.
- **Report:** the `Benchmark report` workflow runs everything on hosted Linux runners, and `bun run bench:publish` writes [benchmarks.md](../benchmarks.md) with its raw data. The committed report is preliminary: S1–S3, S5, S8, S9, S12 and S13 from one CI run on the engine with its thread pool; S4 and S11 are missing, because that run was stopped by the decision below.
- **Preliminary findings** (hosted 4-vCPU runners): over 10,000 invoices the native engine renders about 845 per second at 131–154 MiB peak RSS, the WebAssembly engine in a worker pool 725–792, pdfmake 73–135 and React-PDF 59–78 at 6.6–7.6 GiB; under S13 load the native engine's timer drift p99 is 3.4–3.6 ms against about 30 ms on WebAssembly, 154–311 ms for pdfmake and 288–439 ms for React-PDF; S12 takes 1.7–1.8 s at about 0.86 GiB peak RSS (the engine thread pool cut it from about 1.53 GiB on Linux). Locally, before the thread pool, S11 took 13–15 s natively at about 2.6 GiB peak RSS, and the WebAssembly engine took about 30 times as long under Node.js as under Bun (511 s against 18 s).

Maintainer decision (01.12.2026): the benchmark report, CI budgets and the profiling pass (S8, S12, S13, peak RAM, allocation audit, allocator choice) move to the end, after Phase 6 and before Phase 7; the Phase 4 exit is checked then. Until then the `Performance` and `Benchmark report` workflows run on demand only (the report also with the `benchmark-report` label), and the CI `benchmarks` job only smoke-tests the harness.

Moved on from the benchmark round, to the measuring phase: the pull-request and main triggers of the budget check and the weekly report, new baselines (the native binary has grown since, for example with PDF/A), making `budgets ubuntu-latest` a required check (a repository setting), `renderMany()` for S8 on the native engine, S6 and S7, the other libraries of the plan (PDFKit, jsPDF, pdf-lib, Typst), the dedicated benchmark machine and instruction counts (D-12; the machine and a CodSpeed account are the maintainer's), charts and the documentation site, verifying Bun's `maxRSS`, and a time budget for S4 on Linux runners (24 % spread between runners).

## Phase 5 – `0.5.0` "Standards"

- PDF/A-2b/2u/3b output (subject to the D-20 capability check in Spike D), output intents, XMP metadata.
- Embedded files with relationship metadata; ZUGFeRD/Factur-X attachment recipe (the XML itself is provided by the caller). Factur-X needs krilla's custom XMP schema support, which is only on krilla `main` today.
- Tagged PDF with PDF/UA-1 output from the semantic IR; reading order, table header associations, artifacts for headers/footers, alt text enforcement in `strict` mode.
- veraPDF and Mustang validation in CI.

Exit: corpus documents validate as PDF/A-3b and PDF/UA-1; a ZUGFeRD EN 16931 sample validates with Mustang.

Status (01.12.2026) – PDF/A and ZUGFeRD; details in [05 – API](05-api.md#standards-and-attachments-phase-5):

- **PDF/A-2b, 2u, 3b, 3u:** `<Document standard="pdf-a-3b">` (IR `standards`, at most one per family) through krilla's validators at the pinned revision: sRGB output intent with krilla's CC0 ICC profile, `pdfaid` in the XMP metadata, ICC-based colors. What a standard forbids fails with the new error code `STANDARD_VIOLATION` and the IR path, never with a file that claims a conformance it lacks: a missing `creationDate` (the engine never reads the clock), letterheads, attachments in PDF/A-2 (it allows only PDF/A files, which the engine cannot verify), characters without a glyph, fonts that forbid embedding, SVG gradients that need PostScript. Documents without a standard keep their bytes.
- **Attachments:** `attachments` (IR field, `Document` prop, factory, React path) with MIME type, description, `relationship` (`/AFRelationship` in PDF/A-3) and an opt-in `modificationDate` (PDF/A-3 falls back to `creationDate`); the bytes travel as asset buffers of their own.
- **Factur-X / ZUGFeRD 2.1+:** `facturX={{ conformanceLevel }}` writes the `fx` XMP descriptor and its PDF/A extension schema with krilla's custom XMP schemas, already on the pinned revision `e750d27` (no krilla bump). The [ZUGFeRD recipe](../recipes/zugferd.md) attaches the caller's XML; the engine never creates or parses it.
- **Validation in CI:** the new `Standards` workflow renders all 11 corpus documents as PDF/A-3b (letterheads left out) and validates them with veraPDF 1.30.4, and validates the recipe's invoice with the synthetic EN 16931 XML in `fixtures/zugferd/` with Mustang 2.26.0 (PDF and XML). Both are pinned jars with verified SHA-256 checksums; `bun scripts/validate-pdf.ts` runs the same locally and takes more veraPDF flavours (`--flavour ua1` for the PDF/UA-1 branch).
- **Tests:** Rust behaviour tests (conformance parts, output intent, XMP, attachments with every relationship, Factur-X descriptor, every refused feature, determinism), TypeScript tests (props, factory, encoder buffers, errors, React parity), the WebAssembly parity test with a PDF/A-3b invoice, and checked snippets in the usage guide and the recipe. The visual and determinism suites are unchanged.

Moved on from the PDF/A part: flattening letterheads for PDF/A (drawing another PDF's page needs a content check krilla does not do), accepting PDF/A files as attachments in PDF/A-2, PDF/A-1 and PDF/A-4, ZUGFeRD 1.0/2.0 XMP schemas, generic custom XMP properties, `registerFont` (fonts feed the engine's shaped-run and SVG caches and the render threads share the registry; adding fonts while renders run needs a locked registry or a new engine, and `createEngine({ fonts })` covers the need today), `Disposable` on the engine (lifecycle work outside the standards scope: the Node-API class, both backends and the worker engine's `terminate()` should share one disposal model; a small follow-up PR), and `RenderOptions.compression` (krilla has a fixed level; needs an upstream option). `RenderOptions.standard`, `attachments` and `deterministic` are settled: the first two are `Document` props, and every render is deterministic.

Status (01.12.2026) – tagged PDF and PDF/UA-1 ([05 – API](05-api.md#tagged-pdf-and-pdfua-1-phase-5), [design](04-architecture.md#d-03--layout-and-pagination-model)):

- **Output:** `tagged` and the standard `pdf-ua-1` write a structure tree in document order from the IR's roles: paragraphs, `H1`–`H6`, sections, lists with labels and bodies, figures with alt text, tables with `THead`/`TBody`/`TFoot`, `Scope`, spans and regular rows (data tables included), links with their annotations, `Lang` where it changes. Headers, footers, page numbers, backgrounds, decoration, repeated header rows and running totals are artifacts; a node split over pages stays one element. PDF/UA-1 requires title and language, sets `DisplayDocTitle`, writes the XMP identification and refuses letterheads.
- **Alt text and roles:** missing alt text is `MISSING_ALT_TEXT` (warning), `INVALID_DOCUMENT` in `strict` mode and `STANDARD_VIOLATION` in PDF/UA-1; `alt=""` and `role="artifact"` mark decoration; unknown roles are `UNKNOWN_ROLE`.
- **Validation:** all corpus documents, rendered as PDF/UA-1 (letterheads left out, as for PDF/A), pass veraPDF 1.30.4's PDF/UA-1 profile in the `Standards` workflow (`--flavour ua1`); a new `accessibility` corpus document is PDF/UA-1 itself, so the snapshot, visual, determinism, React and WebAssembly parity suites cover tagged output. Rust tests read the structure tree back from the PDF for every node kind.

Moved on: inline structure (`Span`, `Link`, `Em`, `Strong` in a paragraph) with inline text runs, `Note`/`Reference`/`TOC`/`Formula`, `Headers` for irregular tables, list numbering detection, figure `BBox`, PDF/A-2a/3a on top of the PDF/A work, and PDF/UA-2 (after 1.0).

Status (01.12.2026): **complete.** The exit criteria pass in the `Standards` workflow (PRs #42 and #43): every corpus document validates as PDF/A-3b and as PDF/UA-1 with veraPDF 1.30.4 (letterheads left out), and the ZUGFeRD recipe's EN 16931 invoice validates with Mustang 2.26.0. Follow-up before the Phase 7 API review: `registerFont` and `Disposable` as one engine lifecycle step for the Node-API class, both backends and the worker engine.

## Phase 6 – `0.6.0` "Typography and i18n"

- Bidi/RTL, complex scripts, font fallback chains, emoji/color fonts, variable fonts.
- Hyphenation (language-aware), justification, optional optimal (Knuth–Plass-style) line breaking.
- Locale-aware number formatting is **not** an engine concern; documented as caller responsibility.

Exit: typography corpus (S6) passes text round trip and visual checks.

Status (01.12.2026) – Phase 6b line breaking; API in [05 – API](05-api.md#d-08--styling-classname-with-tailwind-semantics) ("Settled in Phase 6b"):

- **Hyphenation:** `hyphens-none`/`-manual`/`-auto` and typed `hyphens`; soft hyphens break with a hyphen unless `hyphens-none`. `hyphens-auto` uses hypher 0.1.8 (Knuth–Liang tries, no dependencies, no `unsafe`; chosen over `hyphenation` 0.8.4, which embeds all languages or US English only and pulls in build-time dictionaries) for the node's `lang`: `de`, `en` (also `en-GB`, with the American patterns), `es`, `fr`, `it`, 249 KiB of tries (German alone 201 KiB). The shipped WebAssembly module grows from 7,868,226 to 8,164,222 bytes (+3.8 %; gzip 2,628,160 → 2,829,782, +7.7 %, as the tries compress poorly). Dutch patterns are LPPL-only and sit behind the `hyphenation-dutch` feature until the pattern license review; `hyphenation-full` embeds all 48 languages. The hyphen is the font's U+2010/`-` glyph and extracts as U+00AD (verified by a text round trip through hayro); `hyphens-auto` without patterns warns `NO_EFFECT`.
- **Justification:** `text-justify` stretches word separators equally (last line and lines before `\n` start-aligned, no letter spacing), also with hyphenation, mixed fonts, right-to-left lines, links and table cells. The `typography` and `pagination` corpus documents already used `text-justify`, so their snapshots and baselines changed; every other document renders byte-identically.
- **Wrap styles:** `text-pretty` selects a Knuth–Plass total-fit breaker (badness from adjustment ratios, fitness classes, hyphen and consecutive-hyphen demerits, a short-last-line cost; checked against brute force), `text-balance` the narrowest width with the greedy line count; greedy stays the default. A sanity check, not a benchmark: an 1,800-word justified, hyphenated paragraph shapes and breaks in well under a second in a debug build.
- **Tests:** Rust behaviour tests per language, for soft hyphens, justification and both breakers, property tests for every breaker and pagination with the new classes, the `s6-line-breaking` corpus document (snapshot, visual baseline, determinism, WebAssembly parity, text round trip) and TypeScript API tests.

Moved on from Phase 6b: reshaping line-end fragments, so hyphenation points inside ligatures (`of|fice`) and in cursive or Indic scripts can be used; hyphenation in right-to-left runs; inter-character justification for CJK and Thai; `hyphenate-limit-chars`-style options and per-document exception words. The `line-breaking` document is part of the S6 corpus as `s6-line-breaking` since Phase 6a merged.

Status (01.12.2026) – Phase 6a scripts and fonts ([API](05-api.md#scripts-directions-and-fonts-phase-6a)):

- **Bidi/RTL:** `dir` (`ltr`/`rtl`/`auto`) on documents, views, texts, tables and cells drives paragraph direction and `text-start`/`text-end`, the `rtl:`/`ltr:` variants and logical sides, Taffy's direction (flex, grid, blocks) and right-to-left table columns; without `dir` nothing changes. Lines break in logical order and reorder per line; glyph runs are written in logical order with right-to-left words as `/ReversedChars`, so extraction is logical.
- **Complex scripts:** script and `lang` reach the shaper per run; Thai, Lao, Khmer and Myanmar break with ICU's dictionaries (`line-break-dictionaries`, default on). Measured once for the size budget: the Windows x64 addon grows from 10,295,808 to 11,484,672 bytes, the WebAssembly module from 7,816,084 to 8,963,222 (gzip 2,612,938 → 3,286,994), almost all of it dictionary data.
- **Fallback, emoji, variable fonts:** the chain is the family stack, the default family, then registered fonts (user before bundled); emoji presentation prefers color fonts, text presentation the others; uncovered characters warn with `MISSING_GLYPH` (`FONT_NOT_FOUND` in strict mode). COLRv1 and CBDT emoji render through krilla; one variable font file serves every weight, width and slant (`font-stretch-*`, `fontVariationSettings`).
- **S6 corpus:** `s6-bidi`, `s6-complex-scripts`, `s6-fonts` (Arabic, Hebrew, Devanagari, Thai, Chinese, emoji, a variable font) and 6b's `s6-line-breaking` (hyphenation, justification, wrap styles) with visual baselines, snapshots, native/WebAssembly parity and a hayro-based text round trip (`tests/typography.rs`); corpus engines register `fixtures/fonts/corpus.json`. The Latin documents' output is unchanged.

Moved on from 6a: language-specific CJK font selection and per-script fallback lists, synthetic bold/italic, vertical text, sbix/SVG emoji tests (no OFL test font), a second, independent extractor (pdf.js) for the round trip, viewer spot checks of right-to-left copy and paste (release checklist), and hyphenation in right-to-left runs (Phase 6b leaves right-to-left runs without hyphens; the painter would place a hyphen at the left end of the last word).

Status (01.12.2026): **complete.** The exit criterion passes on `main` (PRs #44 and #45): every `s6-*` document of the typography corpus (bidi, complex scripts, fonts, line breaking) round-trips its text through hayro in `tests/typography.rs` and matches its visual baseline, display-list snapshot, determinism and native-vs-WebAssembly parity checks. Maintainer decision (02.12.2026): the Thai/Lao/Khmer/Myanmar line-break dictionaries stay on by default despite their build size (WebAssembly gzip +26 %); ICU's smaller LSTM models are not used. Still open for the maintainer: the LPPL-only Dutch hyphenation patterns (behind `hyphenation-dutch`).

## Phase 7 – `0.9.x` "Release candidate"

- API review and freeze; IR schema v1 with forward-compatibility rules.
- Security review, extended fuzzing campaign, soak tests (release preparation only).
- Complete docs, recipes, migration guides (React-PDF, pdfmake, PDFKit), compatibility matrix, documented limits.
- Rust crate publication decision (D-18).

Exit: no open P0/P1 issues; all platforms and runtimes green; benchmark report current.

Status (01.12.2026) – Phase 7a, API review, engine lifecycle and the IR v1 proposal; details in [05 – API](05-api.md#engine-lifecycle-phase-7a) and [04 – Architecture](04-architecture.md#ir-versioning-and-forward-compatibility-phase-7a-proposal):

- **Engine lifecycle** for `createEngine()` on both backends and for the worker engine: `registerFont()` (copy-on-write font sets in Rust, so renders keep the fonts they started with and output stays deterministic; the default family never changes; parsed SVGs cached per font generation), `close()` with the new error code `ENGINE_CLOSED` (renders in progress are cancelled with `ABORTED`, the native handle, the WebAssembly instance or the worker is released), `using`/`await using`. `WorkerEngine.terminate()` is renamed `close()`. Rust behaviour tests (concurrent renders while registering, pinned font sets, unchanged bytes) and TypeScript tests on both backends, the worker protocol and the typed API.
- **API review** of every export and IR field in 05 – API: non-breaking fixes (`FontSource` with `ArrayBuffer`, the props' IR types exported by name, planning drift), inconsistencies, eight proposed breaking changes, internal exports and `@experimental` candidates, and a decision checklist for the maintainer.
- **IR v1 proposal:** forward-compatibility rules (version first, must-understand within a version, additive minor releases, deprecation, `null`); the decoder reports a foreign version before unknown fields, and `createEngine` refuses a binding that reads another IR version. `IR_VERSION` stays 0; the freeze and IR v1 wait for the maintainer.

Moved on from Phase 7a: the proposed breaking changes and the freeze (maintainer decisions), IR paths in serde's unknown-field errors (needs a path-tracking deserializer), `Engine.version`, and the security review and fuzzing campaign of the parallel Phase 7c branch.

Status (01.12.2026) – Phase 7c security review and extended fuzzing ([07 – Security](07-security.md#security-review-phase-7), [08 – Testing](08-testing.md#fuzzing-phase-7c)):

- **Review:** every entry point against the threat model. Fixed with regression tests: SVGs that crashed the process (reference cycles usvg misses, runs of empty path commands, arcs split into endless segments) or exhausted memory and CPU (markers inside markers, content converted per reference, huge radii, backtracking `<style>` selectors, deep nesting), now measured before usvg converts them; XMP injection through `meta.lang`; a `text-balance` loop on very wide lines and unbounded `text-pretty` work; attachment names; package imports that escaped `themeFromCssFile()` confinement, its import and warning limits; a worker answer that stalled the queue.
- **Fuzzing:** seven new targets (`svg`, `image`, `letterhead`, `font`, `theme`, `channel`, `fields`) next to `markup` and `ir_json`, seeded from `fixtures/` with dictionaries; every target runs 60 seconds per pull request, and a manual extended campaign (`workflow_dispatch`, minutes per target) uploads corpora and crashes.
- **Supply chain:** `bun audit` and cargo-deny clean; two informational "unmaintained" advisories (rustybuzz, ttf-parser) through usvg; licenses of the Phase 4–6 additions checked.

Open maintainer decisions: the LPPL-only Dutch hyphenation patterns (non-default feature), a per-render pixel budget for raster images, reporting the usvg/svgtypes/kurbo defects upstream, and whether cargo-deny fails on unmaintained transitive crates. Moved on: size checks before copying into WebAssembly memory and the module's crash handling (a follow-up to the Phase 7a engine lifecycle). Soak tests stay with release preparation.

## `1.0.0`

- Stable TypeScript API and IR v1 under SemVer.
- Supported runtimes/platforms as listed in [09 – Delivery](09-delivery.md#supported-platforms-v1-target).
- PDF/A and PDF/UA-1 output, ZUGFeRD-ready attachments.
- Published benchmarks and methodology.

## After 1.0 (candidates, prioritized by user demand)

| Feature                                                  | Notes                                                                                                                                |
| -------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------ |
| Digital signatures (PAdES B-B/B-T)                       | Incremental update with signature placeholder; signer callback for HSM/KMS; separate optional package to keep crypto out of the core |
| Table of contents with page references, cross-references | Needs multi-pass layout (convergence loop)                                                                                           |
| AcroForm fields                                          | Fillable forms in generated documents                                                                                                |
| Prepared templates (`engine.prepare`)                    | Only if benchmarks show resolve/transfer dominate batches                                                                            |
| True incremental streaming                               | Flush page content while laying out; only if measurements show a real benefit                                                        |
| PDF 2.0 / PDF/UA-2                                       | Once tooling and validator support are mature                                                                                        |
| Merging/importing arbitrary existing PDFs                | Beyond letterhead backgrounds (Phase 2); requires a robust PDF reader; separate module                                               |
| WASM threads                                             | Opt-in build for cross-origin-isolated pages                                                                                         |
| CLI and other language bindings                          | The JSON IR makes a CLI and Python bindings cheap                                                                                    |
| E-invoice XML generation                                 | Separate package (for example `@rentnerkev/e-invoice`); EN 16931 validation is its own domain                                        |
