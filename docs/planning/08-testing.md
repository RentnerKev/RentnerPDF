# 08 – Testing strategy

Status: **Accepted (30.11.2026)**, extended for React, `className` and framework integration. Decision: D-15 (visual regression renderer).

A PDF engine fails in ways unit tests rarely catch: content silently overflows, a glyph maps to the wrong Unicode character, a viewer rejects a file, a table row vanishes at a page break. The strategy therefore layers fast deterministic tests with output-level verification.

## Test pyramid

| Layer                 | What                                                                                                                                                                                                                       | Tooling                                                                                          | Where                                                 |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ----------------------------------------------------- |
| Unit / algorithm      | Style parsing, unit conversion, line breaking, table track sizing, cache behavior                                                                                                                                          | `cargo test`; colocated tests only for private algorithms                                        | `core/crates/*/tests`, rare inline modules            |
| Layout snapshots      | IR fixture → display list per page (boxes, glyph runs with position, width, font and text) as readable text                                                                                                                | Own snapshot helper with line diff and update mode                                               | `src/layout/tests`, `tests/snapshots/`                |
| Layout invariants     | Generated documents: every input node appears exactly once (or in documented fragments), no fragment exceeds its page content box, page count is monotonic in content size, pagination always terminates                   | `proptest`                                                                                       | Rust tests                                            |
| PDF structure         | Output parses, xref is consistent, fonts are embedded and subset, ToUnicode maps exist                                                                                                                                     | `qpdf --check` (Apache-2.0) as an external test tool, plus a Rust PDF parser in tests            | Rust integration tests, CI                            |
| Text round trip       | Extracted text equals the expected logical text (search/copy-paste works, ligatures map back correctly, RTL order)                                                                                                         | Rust-side extraction plus a second, independent extractor (for example pdf.js)                   | Integration tests                                     |
| Visual regression     | Rendered pages compared to approved PNGs with a perceptual tolerance                                                                                                                                                       | hayro, see D-15                                                                                  | `core/crates/rentnerpdf/tests/visual/`                |
| Standards conformance | PDF/A, PDF/UA validation; ZUGFeRD/Factur-X validation                                                                                                                                                                      | veraPDF and Mustang CLI jars (pinned, SHA-256 checked) on Java; `bun scripts/validate-pdf.ts`    | `Standards` workflow, local script                    |
| TypeScript API        | Factories, own JSX runtime (async components, context), React path (hooks, context, `use()`/Suspense, asset registry), error mapping, conditional exports                                                                  | `bun test`                                                                                       | `web/src/tests`                                       |
| Authoring parity      | The same document written with factories, own JSX and React produces identical IR and byte-identical PDFs                                                                                                                  | Shared fixtures                                                                                  | `web/src/tests` + Rust                                |
| `className` engine    | Every supported utility, variant, modifier and arbitrary value against expected computed styles; last-class-wins; unsupported-class warnings; output identical with and without `twMerge`                                  | Table-driven Rust tests generated from the support matrix; `tailwind-merge` v3 cross-check in TS | Rust tests, `web/src/tests`                           |
| Themes                | `themeFromCss()` on real Tailwind v4 themes (default theme, `--color-*: initial` resets, `--rentner-*` tokens), color conversion (`oklch()` → sRGB) against reference values                                               | Rust tests + fixtures                                                                            | Rust tests                                            |
| React compatibility   | React path against the supported React 19 minors (as the sibling packages test 19.0 and the latest 19.x)                                                                                                                   | CI matrix                                                                                        | CI                                                    |
| Type contracts        | Public types accept valid and reject invalid props (`@ts-expect-error` cases); identical prop types for own runtime and React components                                                                                   | `tsc` on a type-test project                                                                     | `web/src/tests/types`                                 |
| Framework consumers   | Packed tarballs in a temporary copy of TanstackDummy (server function/route, Vite/Nitro build, Node/Bun/Cloudflare presets), plus minimal Bun, Node and Next.js consumers; IntelliSense setup checked manually per release | Consumer verification scripts                                                                    | CI (release) + checklist                              |
| Cross-runtime         | Same fixtures under Node LTS lines, Bun, Deno; WASM in Chromium/Firefox                                                                                                                                                    | `bun test`, `node --test`, Playwright                                                            | CI matrix                                             |
| Package/consumer      | Packed tarballs installed into clean consumer projects with npm, pnpm, Yarn and Bun on each OS                                                                                                                             | Consumer verification script, as in sibling packages                                             | CI + release                                          |
| Fuzzing               | IR decoder, React markup parser, SVG, raster image, letterhead PDF and font ingestion, CSS theme reader, columnar channel, document fields, each with a full render (`className` through the IR targets)                   | `cargo-fuzz` (libFuzzer, nightly toolchain in a separate lane); ClusterFuzzLite later            | CI smoke run, manual campaign; seeds from `fixtures/` |

## Shared fixtures (contract tests)

The IR is the contract between TypeScript and Rust. A shared fixture corpus (`tests/fixtures/ir/*.json` plus assets) is consumed by both sides:

- TypeScript tests assert that factories/JSX produce exactly these IR documents.
- Rust tests assert that these IR documents decode, validate and render.
- Edge cases are explicit: unknown node types, missing optional fields vs `null`, invalid units, oversized numbers, unknown enum variants (forward compatibility).

## D-15 – Visual regression renderer

| Option                                   | Pros                                                                 | Cons                                                                                   |
| ---------------------------------------- | -------------------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| A. Pure-Rust renderer (hayro)            | Deterministic across OSes, no native deps, easy in CI, same language | Younger than pdfium; may miss rendering differences real viewers have                  |
| B. PDFium (Chrome's engine) via bindings | What most users see in Chrome; mature                                | Native binary download, platform-specific, larger CI setup                             |
| C. Poppler/MuPDF CLI                     | Mature                                                               | GPL/AGPL tooling (acceptable as test-only tools, but needs care), platform differences |
| D. pdf.js in Playwright                  | What Firefox users see                                               | Slow, browser-dependent                                                                |

**Recommendation:** A for the per-PR visual suite (deterministic, fast). Add B in a scheduled cross-viewer job that renders the same corpus to catch viewer-specific problems. Before every minor release, a manual spot check in Acrobat Reader, Chrome and Firefox, documented in the release checklist.

### Implementation (Phase 1 step 5b)

- **Corpus.** The Phase 1 exit documents are written with the public JSX API in `web/src/tests/corpus` (placeholder data only): an invoice-like DIN 5008 letter without tables (with a PNG logo), typography, flex and grid (with JPEG `object-cover`/`object-contain`, PNG with alpha, GIF and WebP), multi-page flow with keep and break rules, and page sizes; Phase 2 round 1 adds multi-page tables (repeated header rows, zebra rows, running totals, spans, column widths, vertical alignment), graphics on stationery (a letterhead PDF, SVGs fitted by `preserveAspectRatio` and `object-*`, every `object-fit` mode and position) and navigation (internal and external links, anchors, nested heading bookmarks, a link box split across pages, creator and creation date). `bun run fixtures:generate` writes them as the engine receives them to `fixtures/documents`: `<name>.json` with the IR and, for documents with images, `<name>.assets.json` with the image, SVG and PDF files below `fixtures/` in asset order. A TypeScript test fails when the committed files drift from the JSX and checks that every document renders without warnings in `strict` mode.
- **Snapshots.** Each document's display list (the boundary between layout and the PDF writer) is dumped per page as one line per rectangle, glyph run, image, embedded PDF page and link area, followed by the anchors and the outline, in `core/crates/rentnerpdf/tests/snapshots/<document>.txt`. Link annotations, named destinations and bookmarks are invisible to the visual suite; the snapshots and the PDF-object tests in `tests/navigation.rs` cover them. The display list is internal, so the test is colocated (`src/layout/tests/snapshots.rs`) instead of adding a test-only public API. A small own helper (plain text files, a line diff in the failure message, `RENTNERPDF_UPDATE_SNAPSHOTS=1`) replaces `insta`: it needs no dependency and no extra CLI.
- **Visual regression.** [hayro](https://github.com/LaurenzV/hayro) 0.9.0 (released 02.11.2026, MIT OR Apache-2.0, pure Rust, by the author of krilla, six releases in 2026 and a regression suite of over 1,000 PDFs) rasterizes every page at 1 px per point (72 dpi) on white. It is pinned exactly, because the baselines depend on it. Its rasterizer runs on the scalar SIMD level, so CPUs with different SIMD support (x86-64 levels, ARM64) produce the same pixels. A pixel differs when one RGB channel differs by more than 2 of 255; a page fails when more than 16 pixels differ, which moved text or changed colors exceed by orders of magnitude. Failures write `actual`, `expected` and `diff` PNGs to `core/target/tmp/visual/`; `RENTNERPDF_UPDATE_BASELINES=1` (`bun run test:visual:update`) rewrites changed baselines. The 22 baseline pages take about 0.9 MB.
- **Determinism.** Rust tests render every corpus document repeatedly, with two engines and on four threads at once and require identical bytes and no time stamps (a document may set its creation date, which must then appear exactly); the TypeScript test does the same through the native binding (JSX and IR input, separate engines, concurrent and synchronous renders). Across platforms, the `Rendering` workflow renders the corpus on Linux and Windows (`examples/render-documents.rs`) and compares the SHA-256 hashes; macOS has no CI jobs (maintainer decision 01.12.2026) and is served by the WebAssembly backend. Native versus WebAssembly is covered by the parity test of the WASM backend (`web/src/tests/wasm/parity.test.tsx`), which renders every corpus document with both backends and requires identical bytes. Nothing may differ between platforms, backends or debug and release builds; any difference is a bug.
- **Follow-ups.** The PDFium cross-check from D-15 needs a pinned, checksum-verified PDFium build in a scheduled job and is not part of this step.

### Implementation (Phase 3 round 1, React path)

- **React tests** (`web/src/tests/react`, `bun test`): the markup of every component (prop serialization, slots, the asset registry, data tables in the channel), hooks and context (`useContext`, `use(Context)`, `useState`, `useMemo`, `useRef`, `useId`; effects never run), `use()` with and without `<Suspense>`, errors outside and inside `<Suspense>` and rejected data (every one fails the render with React's component stack), `timeoutMs`, `signal`, `INCOMPLETE_RENDER` for React's abort output, and engine errors mapped back to the owner stack of the element at their IR path.
- **Authoring parity:** an invoice written once for both JSX paths (`web/src/tests/react/scenarios`, a test asserts that the files differ only above a marker: pragma and imports) and every corpus document, converted element by element to the React components, render byte-identical PDFs through the own runtime and React; the WebAssembly parity test renders the React invoice on both backends. S14's three authoring paths render byte-identical PDFs in the benchmark harness tests.
- **Framework integration (D-23):** the `Platforms` workflow builds a TanStack Start fixture of our own (`.github/fixtures/tanstack-start`) against the packed tarballs with Nitro's `node-server` and `bun` presets on Linux and Windows, runs each server output away from the project and requests its PDF route, checks the client bundle for engine code and runs the Vite dev server (`bun run pack:framework` locally). Next.js and a copy of the TanstackDummy reference app were checked locally; see [`docs/recipes`](../recipes/README.md).
- **Type contracts:** `web/src/tests/types/react.tsx` asserts that every React component takes the shared props with `ReactNode` and that the non-node props of both paths are identical.
- **React compatibility:** the `react` job of the CI workflow installs React 19.0.0 (the oldest supported release), `latest` and `canary` and runs the React tests with React's development and production builds plus a Node.js smoke test of the built package (`.github/scripts/ci/react-smoke.ts`).
- **Package:** a test asserts the `./react` export, that `react` and `react-dom` are optional peers only and that no module outside the React entry imports them.

## Determinism as a test property

With `deterministic: true`, the same input must produce **byte-identical** PDFs on every platform and in both native and WASM builds. This needs:

- No hash-map iteration order in output paths (use ordered maps or sorted keys).
- Platform-independent float math in layout (avoid platform `libm` differences for transcendental functions; use a pure-Rust math implementation where they occur).
- Fixed document IDs and no timestamps in deterministic mode.

A CI job compares output hashes across the platform matrix. This catches nondeterminism early and lets users cache PDFs by input hash.

## Test corpus

A curated corpus drives snapshots, visual tests, conformance checks and benchmarks alike:

- Typical business documents: invoice, quote, delivery note, report with charts, certificate, ticket, letter (DIN 5008 layout).
- Stress: 10,000-row table, 1,000-page document, deeply nested flex/grid, large images.
- Typography: Latin with ligatures/kerning, German hyphenation, Arabic/Hebrew (RTL + bidi), Devanagari/Thai (complex shaping), CJK, emoji (color fonts), variable fonts.
- Hostile: fuzz-found crashers (regression), malformed fonts/images/SVGs, limit-breaking documents.

Fonts in the corpus must have redistributable licenses (OFL, Apache-2.0). Test data uses synthetic placeholder names and addresses only.

## Standards validation (Phase 5)

The `Standards` workflow renders every corpus document as PDF/A-3b and checks it with veraPDF 1.30.4, then runs the ZUGFeRD recipe with the synthetic EN 16931 invoice (`fixtures/zugferd/factur-x.xml`) and checks the PDF and its XML with Mustang 2.26.0. Corpus documents with letterheads are rendered without them, because PDF/A does not allow embedded PDF pages (the engine refuses them with `STANDARD_VIOLATION`). Both validators are self-contained jars from Maven Central, pinned with SHA-256 checksums in `scripts/standards/tools.ts`; containers are not needed. Locally, with Java 17 or later: `bun scripts/validate-pdf.ts --install`, then `bun scripts/validate-pdf.ts --flavour 3b --zugferd` (veraPDF's flavour names; repeat `--flavour` for several, `ua1` for PDF/UA-1). Rust behaviour tests (`tests/standards.rs`) check the PDF objects, XMP, errors and determinism; the WebAssembly parity test renders a PDF/A-3b invoice with an attachment on both backends.

## Fuzzing (Phase 7c)

`core/fuzz` holds nine cargo-fuzz targets; each renders with the bundled Noto Sans and tight limits and accepts any outcome but a panic, a hang or an `INTERNAL` error:

| Target       | Input                                                                                            | Seeds                               | Dictionary    |
| ------------ | ------------------------------------------------------------------------------------------------ | ----------------------------------- | ------------- |
| `markup`     | React markup                                                                                     | –                                   | `markup.dict` |
| `ir_json`    | IR JSON                                                                                          | `fixtures/documents`, `fixtures/ir` | `ir.dict`     |
| `svg`        | An SVG asset                                                                                     | `fixtures/images`                   | `svg.dict`    |
| `image`      | A raster image asset                                                                             | `fixtures/images`                   | –             |
| `letterhead` | A letterhead PDF                                                                                 | `fixtures/pdf`                      | –             |
| `font`       | A font file, registered and used for mixed-script text                                           | `fixtures/fonts`                    | –             |
| `theme`      | Theme CSS and a JS override, then classes that read the theme                                    | `fixtures/themes`                   | `css.dict`    |
| `channel`    | The columnar channel's buffers for a data table, through JSON and markup (structured input)      | –                                   | –             |
| `fields`     | Metadata, standards, attachments, Factur-X, links, ids, bookmarks, roles, languages (structured) | –                                   | –             |

The `Fuzz` workflow runs every target for 60 seconds, in parallel, on pull requests and main pushes that touch `core/`, `fixtures/` or the fonts; the seeds are the fixture directories themselves (read, never written). The first campaigns (5 minutes per target, 02.12.2026) found two hayro-syntax panics on malformed letterheads and three panics in krilla's font handling (32-bit glyph ids, contourless glyphs with point data, 0 units per em); the other seven targets ran clean. All are fixed: the letterhead panics with hayro-write and hayro-syntax 0.9 (07 – Security, "Security review (Phase 7)"), whose crashing inputs are in `fixtures/pdf/malformed` and `tests/letterhead.rs`. A later smoke run found a 16-bit overflow in subsetter 0.2.6 on a malformed `name` table; fonts whose `name` table it cannot subset are refused at registration (`fixtures/fonts/malformed`, `tests/text/fonts.rs`). The extended campaign is manual: `workflow_dispatch` with the minutes per target (1 to 300), on Linux; it uploads every target's grown corpus and any crashing input as artifacts. Soak tests stay release preparation. cargo-fuzz does not link on Windows without the MSVC AddressSanitizer runtime (also with `--sanitizer none`), so fuzzing runs in CI or on Linux. Hostile SVGs, metadata, attachment names and line-breaking inputs found in the Phase 7 review are regression tests in `tests/svg/hostile.rs`, `tests/standards.rs` and `tests/text/optimal.rs`.

## CI placement

| Suite                                                                          | Trigger                                             |
| ------------------------------------------------------------------------------ | --------------------------------------------------- |
| Unit, snapshots, invariants, TS tests, type tests, lint, format                | Every PR                                            |
| Native build + Node/Bun tests on Linux x64                                     | Every PR                                            |
| Full platform matrix (8 native targets + WASM), consumer installs, determinism | PRs touching core/bindings/packaging, main, release |
| Visual regression (hayro)                                                      | PRs and main pushes touching core, fixtures, fonts  |
| veraPDF (PDF/A-3b, PDF/UA-1) / Mustang conformance (`Standards` workflow)      | PRs and main pushes touching core, web, fixtures    |
| Fuzzing smoke run (60 s per target)                                            | PRs and main pushes touching core, fixtures, fonts  |
| Extended fuzzing campaign                                                      | Manual (`workflow_dispatch`), release preparation   |
| Cross-viewer (PDFium)                                                          | Scheduled (nightly/weekly), main, release           |
| Soak tests (long batch runs for leaks)                                         | Release preparation only, per Rentner-Rules         |
