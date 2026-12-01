# 07 – Security concept

Status: **Accepted (30.11.2026)**. Decision: D-14 (resource limits and input policy).

## Threat model

RentnerPDF will run inside multi-tenant SaaS backends, serverless functions and browsers. Assume that **document content, images, fonts and SVGs can come from untrusted end users**, while the engine configuration comes from the integrating developer.

| Threat                                   | Example                                                                             | Mitigation                                                                                                                                                                                                                                                                                      |
| ---------------------------------------- | ----------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Memory corruption in parsers             | Malicious font, PNG or SVG                                                          | Pure-Rust parsers only (no C image/font libraries), `#![forbid(unsafe_code)]` in all core crates, fuzzing                                                                                                                                                                                       |
| Denial of service (CPU)                  | Deeply nested tree, million-row table, content that can never fit a page            | Limits on nodes, depth, pages and text length; cooperative cancellation via `AbortSignal`; a guaranteed-progress pagination rule (see below)                                                                                                                                                    |
| Denial of service (memory)               | Decompression bomb (100k × 100k PNG), huge font collections                         | Check declared image dimensions before decoding, cap decoded pixels and asset bytes, bounded caches                                                                                                                                                                                             |
| Server-side request forgery              | `image({ src: 'http://169.254.169.254/…' })`                                        | Core never performs network or file I/O. Assets are bytes. Optional resolvers live in JS and are explicitly opt-in                                                                                                                                                                              |
| Path traversal / local file disclosure   | `src: '../../etc/passwd'`                                                           | No paths in the core API; `node` helpers only read paths the integrator passes explicitly                                                                                                                                                                                                       |
| SVG-specific attacks                     | External references, entity expansion, scripts                                      | usvg's default image resolver reads **local files** – RentnerPDF installs its own resolver that only accepts embedded raster data URLs; node limit in the XML parser and `<use>` expansion counted before conversion (`max_svg_elements`); scripts and animations ignored; nesting depth capped |
| Malformed fonts                          | Fonts that crash or confuse shapers                                                 | harfrust returns errors instead of falling back; the engine validates fonts at registration and reports `UNSUPPORTED_FONT` instead of failing mid-render                                                                                                                                        |
| Untrusted `className`/theme/markup input | Class strings or CSS themes from end users, pathological markup from the React path | Parsers with length/nesting limits, no CSS `url()` or `@import` fetching (file imports only via the explicit `themeFromCssFile()` helper), unknown input rejected or ignored with warnings                                                                                                      |
| PDF injection                            | User text breaking out of string objects                                            | All PDF serialization goes through the writer's typed API; no string-concatenated PDF syntax                                                                                                                                                                                                    |
| Metadata leaks                           | Producer/timestamps/IDs revealing internals                                         | Configurable metadata; `deterministic` mode with fixed IDs and no timestamps                                                                                                                                                                                                                    |
| Supply chain                             | Compromised dependency, typosquat, hijacked publish                                 | See "Supply chain" below                                                                                                                                                                                                                                                                        |

## Guaranteed progress

Every layout step must either place content or advance to the next page. If a box cannot fit even on an empty page (for example an image taller than the page), the engine applies a documented fallback (scale down, clip, or force-split) and emits a warning. Pagination can therefore never loop forever. This invariant gets dedicated property tests (see [08 – Testing](08-testing.md)).

## D-14 – Resource limits

| Option                                                                                                                            | Pros                                    | Cons                                               |
| --------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------- | -------------------------------------------------- |
| A. No limits by default; opt-in hardening                                                                                         | Never breaks large legitimate documents | Unsafe default for SaaS users who do not read docs |
| B. Generous safe defaults, configurable (`limits: { maxPages, maxNodes, maxDepth, maxImagePixels, maxAssetBytes, maxTextBytes }`) | Safe by default, still flexible         | A few very large documents need configuration      |
| C. Strict defaults                                                                                                                | Most secure                             | Frequent surprises for normal users                |

**Recommendation:** B. Defaults should be roughly two orders of magnitude above typical documents (exact values after the benchmark corpus exists). `limits: 'unlimited'` exists for trusted batch jobs.

Image limits since Phase 1 step 5b (`rentnerpdf::Limits`, Rust API only until `limits` reaches `createEngine` in Phase 4): `max_asset_bytes` caps the asset buffers of one render (default 256 MiB, like the IR input) and `max_image_pixels` caps one image's width × height (default 100 million, near Pillow's decompression-bomb threshold of about 89 million). The pixel count comes from the image header and is checked before anything is decoded; both are `LIMIT_EXCEEDED` errors with the node's path. krilla decodes PNGs with alpha, interlaced or 16-bit PNGs, GIFs and WebPs when an image is created (Phase 1 checked the pixel count only afterwards; since Phase 2 the header is read with `imagesize` first, and a test feeds a 2.5-gigapixel PNG header); the png crate's default limit of 64 MiB of decoded data applies to PNGs on top, and a failing decode is `UNSUPPORTED_IMAGE`.

SVG, link and letterhead input since Phase 2:

- **SVG:** usvg's default image resolver, which reads local files, is replaced: file paths and URLs resolve to nothing, raster `data:` URLs are checked against `max_image_pixels` on their header, nested SVG documents are not loaded. No system fonts are loaded; text uses the engine's fonts. The XML is parsed with a node limit and DTD entities (roxmltree guards against entity expansion), and `<use>` references are expanded and counted against `max_svg_elements` (default 200,000) before usvg converts the document, so reference bombs fail early with `LIMIT_EXCEEDED`; usvg's own limits (1,000,000 elements, nesting depth 1,024) stay as a backstop. SVGZ is rejected, so no decompression bomb reaches the parser. Filters are rasterized by resvg with at most 5,000 pixels per side per filter (krilla-svg's cap).
- **Links:** `href` accepts `#id` and the `http`, `https`, `mailto` and `tel` schemes only; `javascript:`, `file:`, `data:` and relative paths are `INVALID_DOCUMENT`.
- **Letterheads:** PDFs are parsed by hayro-syntax (pure Rust, fuzzed upstream); encrypted files are rejected; only the selected page's content and resources are copied into the output.

Theme input since Phase 3 (D-22):

- **Theme CSS (`themeFromCss()`, `EngineOptions.theme`):** read by a hand-written Rust reader that never fetches anything and never panics: at most 4 MiB and 50,000 custom properties per stylesheet (the rest is ignored), 16 levels of `@layer`/`@media` nesting, 256 stylesheets, 10,000 JS overrides, 32 scope selectors of at most 256 bytes, 32 levels of `var()` references (cycles are detected). Every problem is an `INVALID_THEME` warning, never an error. Property tests (`style/tests/theme_properties.rs`, proptest) feed arbitrary text and CSS token soup to the reader and the theme builder and check that well-formed declarations are read exactly and that the layers resolve in the documented order; a deterministic smoke fuzzer runs next to them. The cargo-fuzz target for the reader joins the fuzzing setup above.
- **Theme files (`themeFromCssFile()`, `@rentnerkev/pdf/node` only):** reads the file the integrator names and follows only relative `.css` imports that stay inside a root directory (default: the entry's directory, after resolving symlinks) and `.css` files of `@rentnerkev/*` packages, resolved like Node from the importing file and confined to their package directory. URLs and other packages are never read; absolute paths and `file:` URLs are refused; each file is read once, cycles are cut. Limits: 64 files, 16 levels of imports, 4 MiB per file, 16 MiB in all. Refused imports are warnings; only a missing entry file throws.

Wall-clock limits are not enforced inside the engine (non-deterministic). Callers use `AbortSignal`; the engine checks a cancellation flag at page and paragraph granularity.

## Rust-side rules

- `#![forbid(unsafe_code)]` in core crates. `unsafe` only appears in binding glue generated by napi-rs or wasm-bindgen.
- Core code does not panic on input: selected Clippy restriction lints (`unwrap_used`, `expect_used`, `panic`, `indexing_slicing` where practical) are denied in core crates. Fuzzing checks the claim.
- Checked arithmetic for sizes and offsets that derive from input (image dimensions, table spans, font tables).
- No global state besides immutable data tables. Caches are per engine.
- No logging of document content. Diagnostics carry node paths, not text.

## Binding-side rules

- Panics are caught at the native boundary and mapped to `INTERNAL` errors. In WASM (`panic = abort`), the JS wrapper discards and re-instantiates the module.
- Input buffers are borrowed only for the duration of a call or copied into engine-owned storage; no JS-owned memory is retained across calls without an explicit reference.
- Native work runs off the JS main thread; a render cannot block the event loop.

## Supply chain

| Measure                                         | Tooling                                                                                                                                                                                                                                             |
| ----------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Advisories, licenses, sources, duplicate crates | `cargo-deny` (one tool instead of cargo-audit + manual license checks)                                                                                                                                                                              |
| JS advisories                                   | `bun audit` on the resolved lockfile (scheduled and on main), as in the sibling packages                                                                                                                                                            |
| No install scripts                              | Native binaries are delivered via platform `optionalDependencies`; no `postinstall`, no download at install time                                                                                                                                    |
| Publishing                                      | npm Trusted Publishing (OIDC) with provenance for **every** package, including platform packages; crates.io Trusted Publishing for crates                                                                                                           |
| Reproducible inputs                             | Pinned toolchains (`rust-toolchain.toml`, `packageManager`), locked dependencies (`--locked`, `--frozen-lockfile`), actions pinned to full commit SHAs                                                                                              |
| Workflow security                               | actionlint plus zizmor (GitHub Actions static analysis with SARIF output), minimal `permissions`, `persist-credentials: false`                                                                                                                      |
| Fuzzing                                         | cargo-fuzz targets from Phase 1 (IR decoder, `className` parser, CSS `@theme` reader, React markup parser, font/image/SVG ingestion), run continuously with ClusterFuzzLite in CI; apply to OSS-Fuzz once the project has the user base it requires |
| Public Rust API                                 | cargo-semver-checks once the crate is published (D-18)                                                                                                                                                                                              |
| Repository hygiene                              | Gitleaks, CodeQL (JavaScript/TypeScript, Rust, Actions), OpenSSF Scorecard, Dependabot (`bun`, `cargo`, `github-actions`) with one-day cooldown                                                                                                     |
| Dependency intake                               | New crates go through the Rentner-Rules dependency checklist (maintenance, advisories, license, transitive graph, binary size)                                                                                                                      |

## Disclosure

`SECURITY.md` with private vulnerability reporting via GitHub, as in the sibling packages. Security fixes are released as patch versions of all supported minor lines (after 1.0: the latest minor only, unless a longer window is promised).

## Out of scope

- Encrypted PDFs (password protection) are not planned for v1. If added later, only AES-256 (PDF 2.0 / revision 6), never RC4.
- Digital signatures (post-1.0) have their own threat model: private keys never pass through the engine; signing happens via a caller-provided signer callback (HSM, cloud KMS) on a precomputed digest.
