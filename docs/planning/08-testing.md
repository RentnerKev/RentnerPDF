# 08 – Testing strategy

Status: **Accepted (30.11.2026)**, extended for React, `className` and framework integration. Decision: D-15 (visual regression renderer).

A PDF engine fails in ways unit tests rarely catch: content silently overflows, a glyph maps to the wrong Unicode character, a viewer rejects a file, a table row vanishes at a page break. The strategy therefore layers fast deterministic tests with output-level verification.

## Test pyramid

| Layer                 | What                                                                                                                                                                                                                       | Tooling                                                                                          | Where                                      |
| --------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------ | ------------------------------------------ |
| Unit / algorithm      | Style parsing, unit conversion, line breaking, table track sizing, cache behavior                                                                                                                                          | `cargo test`; colocated tests only for private algorithms                                        | `core/crates/*/tests`, rare inline modules |
| Layout snapshots      | IR fixture → fragment tree (positions, sizes, page assignment) as readable text                                                                                                                                            | `insta` snapshots                                                                                | `core/crates/*/tests`                      |
| Layout invariants     | Generated documents: every input node appears exactly once (or in documented fragments), no fragment exceeds its page content box, page count is monotonic in content size, pagination always terminates                   | `proptest`                                                                                       | Rust tests                                 |
| PDF structure         | Output parses, xref is consistent, fonts are embedded and subset, ToUnicode maps exist                                                                                                                                     | `qpdf --check` (Apache-2.0) as an external test tool, plus a Rust PDF parser in tests            | Rust integration tests, CI                 |
| Text round trip       | Extracted text equals the expected logical text (search/copy-paste works, ligatures map back correctly, RTL order)                                                                                                         | Rust-side extraction plus a second, independent extractor (for example pdf.js)                   | Integration tests                          |
| Visual regression     | Rendered pages compared to approved PNGs with a perceptual tolerance                                                                                                                                                       | See D-15                                                                                         | `tests/visual/`                            |
| Standards conformance | PDF/A, PDF/UA validation; ZUGFeRD/Factur-X validation                                                                                                                                                                      | veraPDF (container), Mustangproject validator (container)                                        | Scheduled + release CI                     |
| TypeScript API        | Factories, own JSX runtime (async components, context), React path (hooks, context, `use()`/Suspense, asset registry), error mapping, conditional exports                                                                  | `bun test`                                                                                       | `web/src/tests`                            |
| Authoring parity      | The same document written with factories, own JSX and React produces identical IR and byte-identical PDFs                                                                                                                  | Shared fixtures                                                                                  | `web/src/tests` + Rust                     |
| `className` engine    | Every supported utility, variant, modifier and arbitrary value against expected computed styles; last-class-wins; unsupported-class warnings; output identical with and without `twMerge`                                  | Table-driven Rust tests generated from the support matrix; `tailwind-merge` v3 cross-check in TS | Rust tests, `web/src/tests`                |
| Themes                | `themeFromCss()` on real Tailwind v4 themes (default theme, `--color-*: initial` resets, `--rentner-*` tokens), color conversion (`oklch()` → sRGB) against reference values                                               | Rust tests + fixtures                                                                            | Rust tests                                 |
| React compatibility   | React path against the supported React 19 minors (as the sibling packages test 19.0 and the latest 19.x)                                                                                                                   | CI matrix                                                                                        | CI                                         |
| Type contracts        | Public types accept valid and reject invalid props (`@ts-expect-error` cases); identical prop types for own runtime and React components                                                                                   | `tsc` on a type-test project                                                                     | `web/src/tests/types`                      |
| Framework consumers   | Packed tarballs in a temporary copy of TanstackDummy (server function/route, Vite/Nitro build, Node/Bun/Cloudflare presets), plus minimal Bun, Node and Next.js consumers; IntelliSense setup checked manually per release | Consumer verification scripts                                                                    | CI (release) + checklist                   |
| Cross-runtime         | Same fixtures under Node LTS lines, Bun, Deno; WASM in Chromium/Firefox/WebKit                                                                                                                                             | `bun test`, `node --test`, Playwright                                                            | CI matrix                                  |
| Package/consumer      | Packed tarballs installed into clean consumer projects with npm, pnpm, Yarn and Bun on each OS                                                                                                                             | Consumer verification script, as in sibling packages                                             | CI + release                               |
| Fuzzing               | IR decoder, `className` parser, CSS `@theme` reader, React markup parser, font/image/SVG ingestion, full render                                                                                                            | `cargo-fuzz` (libFuzzer, nightly toolchain in a separate lane), ClusterFuzzLite                  | Scheduled CI; corpus in repo               |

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

**Recommendation:** A for the per-PR visual suite (deterministic, fast). Add B in a scheduled cross-viewer job that renders the same corpus to catch viewer-specific problems. Before every minor release, a manual spot check in Acrobat Reader, macOS Preview and Chrome, documented in the release checklist.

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

## CI placement

| Suite                                                                          | Trigger                                             |
| ------------------------------------------------------------------------------ | --------------------------------------------------- |
| Unit, snapshots, invariants, TS tests, type tests, lint, format                | Every PR                                            |
| Native build + Node/Bun tests on Linux x64                                     | Every PR                                            |
| Full platform matrix (8 native targets + WASM), consumer installs, determinism | PRs touching core/bindings/packaging, main, release |
| Visual regression (hayro)                                                      | Every PR touching core                              |
| veraPDF / Mustang conformance, cross-viewer (PDFium), fuzzing (time-boxed)     | Scheduled (nightly/weekly), main, release           |
| Soak tests (long batch runs for leaks)                                         | Release preparation only, per Rentner-Rules         |
