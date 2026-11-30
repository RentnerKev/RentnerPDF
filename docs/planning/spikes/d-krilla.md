# Spike D – krilla capability check

Decision: **D-20 – PDF writer backend** ([03 – Technology](../03-technology.md#d-20--pdf-writer-backend)). Date: 30.11.2026. Status: **Accepted** at the decision gate.

> [!NOTE]
> The spike code was deleted at the Phase 0 decision gate. Code links point to commit [`0ce7af5`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52), where the reproduce steps below still work.

## Question

Can krilla carry RentnerPDF's PDF output (PDF/A-3 with ZUGFeRD/Factur-X attachments, tagged PDF/UA-1, font subsetting, SVG, images), with acceptable memory for large documents, on native targets and `wasm32-unknown-unknown`? Which revision should be pinned until krilla 0.9 is released?

## Setup

| Item            | Value                                                                                                                                                                                                                                                                                                                                                                      |
| --------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Code            | [`core/spikes/krilla`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/krilla) (standalone Cargo workspace, not part of the product workspace), WASM driver [`web/spikes/krilla/wasm-smoke.ts`](https://github.com/RentnerKev/RentnerPDF/blob/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/krilla/wasm-smoke.ts) |
| krilla          | `main` at `e750d27eeb5c5f2ce534209fd90b3206c522d39e` (29.11.2026), crate version 0.8.2; krilla-svg 0.8.1 from the same revision                                                                                                                                                                                                                                            |
| Features        | `raster-images`, `simple-text` (default set); `rayon` measured separately                                                                                                                                                                                                                                                                                                  |
| Font            | Noto Sans Regular (SIL OFL 1.1, license in `fonts/`), embedded and subset by krilla                                                                                                                                                                                                                                                                                        |
| Toolchain       | Rust 1.99.1 (`core/rust-toolchain.toml`), release profile with LTO and `codegen-units = 1`                                                                                                                                                                                                                                                                                 |
| Validator       | veraPDF CLI 1.30.4 (`verapdf/cli:v1.30.4@sha256:3252b49…`), run in Docker via the Kiri context                                                                                                                                                                                                                                                                             |
| Machine         | Windows 11 Pro, Intel Core i7-1255U (10 cores / 12 threads), 24 GB RAM                                                                                                                                                                                                                                                                                                     |
| Runtimes (WASM) | Bun 1.4.5, Node.js 25.8.2; bindings generated with wasm-bindgen 0.2.130                                                                                                                                                                                                                                                                                                    |

Reproduce (from `core/spikes/krilla`):

```bash
cargo test
cargo run --release --bin krilla-spike-cli -- documents ../../target/spikes/krilla/out
cargo run --release --bin krilla-spike-cli -- pages 5000 ../../target/spikes/krilla/out/pages-5000.pdf
docker run --rm -v "<out dir>:/data:ro" verapdf/cli:v1.30.4 --flavour 3b --format text /data/facturx-invoice.pdf
```

## Results

### Standards (veraPDF)

| Document                | Content                                                                                                                                                                                                                                                                                           | Flavour | Result   |
| ----------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------- | -------- |
| `facturx-invoice.pdf`   | PDF/A-3b; embedded `factur-x.xml` (`/AFRelationship /Alternative`, MIME `text/xml`, description, modification date); Factur-X XMP extension schema (`fx:DocumentType`, `DocumentFileName`, `Version`, `ConformanceLevel = EN 16931`); subset Noto Sans; SVG logo as vectors; PNG with alpha; JPEG | `3b`    | **PASS** |
| `accessible-report.pdf` | Tagged PDF: heading (`H1` via `Hn`), paragraph, table with `TH` (column scope) and `TD`, figure with alternative text, header/footer as artifacts, document language and title, outline                                                                                                           | `ua1`   | **PASS** |
| `accessible-report.pdf` | Same document, combined with PDF/A-2a                                                                                                                                                                                                                                                             | `2a`    | **PASS** |

Observations:

- krilla validates during export. The first invoice attempt failed with `ImageInterpolation` because PDF/A forbids interpolated images. Export errors are explicit and typed, which RentnerPDF can map to its own error codes.
- JPEG data is embedded with `/DCTDecode` without re-encoding (passthrough confirmed in the output).
- The Factur-X XMP extension schema needs krilla `main` (custom XMP schemas, PR #486). krilla 0.8.2 cannot produce a complete Factur-X file.
- The ZUGFeRD/Factur-X XML itself was **not** validated (Mustang needs Java; the fixture is synthetic placeholder data). This belongs to Phase 5.
- Tagging rules: `start_tagged` calls must not nest and every identifier must have exactly one parent, otherwise krilla panics or the export fails. RentnerPDF's paint layer must guarantee this by construction.

### Time and memory (native, text-only documents)

A4 pages with 45 lines of text each, shaped per line through krilla's `simple-text` API. Peak memory is the process peak working set (Windows). Three runs each; median shown.

| Pages | Engine time | Peak memory | Output size | Peak / output                  |
| ----- | ----------- | ----------- | ----------- | ------------------------------ |
| 100   | 0.12 s      | 7.3 MiB     | 0.15 MiB    | – (process baseline dominates) |
| 1,000 | 1.06 s      | 11.9 MiB    | 1.45 MiB    | ~8×                            |
| 5,000 | 5.4 s       | 30.0 MiB    | 7.27 MiB    | ~4×                            |

- The `rayon` feature makes no measurable difference here (30.2–30.6 MiB, similar times). krilla parallelizes image processing and stream compression, not text shaping.
- Time is dominated by per-line shaping in `simple-text`. RentnerPDF shapes with its own text stack (Spike B) and passes positioned glyphs (`draw_glyphs`), so these numbers are an upper bound for the writer itself, not engine throughput.
- Memory stays small for a 5,000-page document. The "whole document buffered" design costs about 4× the output size, as the research predicted. This is acceptable for server use and does not block the large-document positioning, because RentnerPDF's own layout memory is the larger risk (see D-11).

### WebAssembly

| Item                                | Result                                                                                                                                                 |
| ----------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Builds for `wasm32-unknown-unknown` | Yes, without code changes (no `rayon`)                                                                                                                 |
| Module size                         | 6.5 MB raw, 2.1 MB gzip. Includes the embedded 0.56 MB test font, krilla-svg (usvg), PNG/JPEG encoders for the test images; `wasm-opt` not applied yet |
| Factur-X invoice in WASM            | 89 ms (Bun), 80 ms (Node.js)                                                                                                                           |
| 1,000 pages in WASM                 | 2.2 s (Bun), 1.4 s (Node.js) vs. 1.06 s native                                                                                                         |
| Determinism                         | The invoice and the 1,000-page document are **byte-identical** across native (serial and `rayon`) and WASM (same SHA-256)                              |

### Dependencies

- 91 crates in the normal dependency tree of the spike.
- Duplicates already inside krilla `main`: `skrifa` 0.42 and 0.44, `read-fonts` 0.39 and 0.41, `font-types` 0.11 and 0.12, `miniz_oxide` 0.8 and 0.9 (krilla vs. krilla-svg/usvg/fontdb). This confirms the binary-size risk noted in 03 – Technology (risk 1).
- The pinned git revision works for builds; crates.io publication stays blocked until krilla 0.9 (consistent with D-18).

## Findings

1. krilla covers every standards requirement checked in this spike, validated by veraPDF: PDF/A-3b with Factur-X attachment and XMP, PDF/UA-1, PDF/A-2a.
2. Memory and time are well within the targets for server use; WASM works and produces byte-identical output.
3. Gaps remain as documented: no signatures, fixed compression level, full-document buffering, unreleased features on `main`, duplicate font crates.

## Recommendation

- **Confirm D-20: krilla as the PDF writer**, behind RentnerPDF's display-list boundary.
- Pin `main` at `e750d27eeb5c5f2ce534209fd90b3206c522d39e` (or a later reviewed revision) until krilla 0.9 is released, then switch to the crates.io release.
- Feed glyphs via `draw_glyphs` from our own text stack, not `simple-text`; consider disabling `simple-text` in the product build to drop the extra shaping dependency.
- Track upstream: configurable compression level, `io::Write` output, and alignment of the font crate versions (krilla-svg/usvg vs. krilla).
- Follow-ups for later phases: `wasm-opt` and feature trimming for the WASM size budget (Phase 4), Mustang validation of real EN 16931 XML (Phase 5), image-heavy documents with and without `rayon` (Phase 4 benchmarks).
