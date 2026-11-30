# Spike C – Boundary transfer (D-06)

Status: **Accepted** (30.11.2026). Decision: [D-06](../04-architecture.md#d-06--bindings-and-boundary-transfer).

> [!NOTE]
> The spike code was deleted at the Phase 0 decision gate. Code links point to commit [`0ce7af5`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52), where the reproduce steps below still work.

Question: how should the document IR cross from JavaScript to Rust without making the architecture unnecessarily complex?

**Result in short.** All candidates decode into one Rust IR, so the choice stays local to one encoder and one decoder. In the paired end-to-end measurement no candidate is fastest everywhere:

- **Tables (S4, S12):** JSON plus a columnar channel for `Table data` (b) is the fastest option on V8, at 0.52–0.69× the time of plain JSON. On Bun it ties with JSON natively (0.92–0.98×); on Bun WASM plain JSON stays ahead (b at 1.03–1.15×). The binary IR (c) is 15–45 % slower than the best JSON-based option here.
- **Large node trees and batches (100,000 nodes, S8):** the binary IR (c) is 21–42 % faster than the best JSON-based option in all four lanes. On V8 most of that lead comes from avoiding the N-API string conversion and `JSON.stringify`, not from faster Rust decoding.
- **Absolute size of the gap:** about 30 ms for a 100,000-node document and about 10 µs per invoice.

**Recommendation:** b. That is JSON for the structure (sent as UTF-8 bytes on WASM) plus the columnar channel for table data, behind one IR model. c stays the measured upgrade path for the structure channel, combined with the columnar layout. Details and reasons: [Recommendation](#recommendation).

## Setup

### Prototype

One prototype IR in Rust ([`transfer-ir/src/ir.rs`](https://github.com/RentnerKev/RentnerPDF/blob/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/boundary-transfer/crates/transfer-ir/src/ir.rs)): `Document { v, meta.title, pages }` with `page`, `view`, `text` and data-driven `table` nodes. Every node carries `cls` (the `className` string), typed `style` fields (`w h p m fs fw color bg`) and an optional `role`; containers have children (`c`), text nodes their content (`x`). Tables follow `<Table data columns>` from [05](../05-api.md#data-driven-tables-keeping-dx-and-performance-together): cells are column-major, text cells in `s`, integer minor units in `i`. All strings are `Cow<str>` and borrow from the input wherever the format allows. Every candidate decodes into exactly these types.

JavaScript builds the tree with small factories (`page()`, `view()`, `text()`, `table()`), which stand in for the JSX runtime: they create IR-shaped objects with stable shapes, so no conversion walk runs before encoding. `table()` extracts the bound columns from the row objects.

| Candidate                 | JavaScript                                                                                                                                                                                                                                          | Crosses as                                               | Rust                                                                                                              |
| ------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| a. JSON                   | `JSON.stringify(tree)`                                                                                                                                                                                                                              | `string` (napi `String`, wasm-bindgen `&str`)            | serde_json with hand-written visitors (`t` is always the first key), borrowed strings                             |
| a′. JSON as UTF-8 bytes   | `JSON.stringify` + `TextEncoder.encodeInto` into a reusable buffer                                                                                                                                                                                  | `Uint8Array` (zero-copy natively)                        | `str::from_utf8` + the same decoder                                                                               |
| b. JSON + columnar        | Table columns are swapped for `{at, len}` references during `JSON.stringify`; text cells are joined and encoded once (`encodeInto`) with UTF-16 end offsets, integer cells go into one `Float64Array`                                               | `string` + `Uint8Array` + `Uint32Array` + `Float64Array` | the same decoder resolves references against the channel; UTF-16 → byte offsets in one pass (none for pure ASCII) |
| c. Binary IR              | Own encoder: tags, varints, `f32` style values, 8-byte aligned `f64` integer columns, string table (class names, colors and headers interned; texts appended), all strings written with one `encodeInto` plus their UTF-16 lengths, reusable buffer | `Uint8Array`                                             | hand-written zero-copy decoder, one UTF-8 validation for all strings                                              |
| MessagePack (reference)   | msgpackr `pack` (`useRecords: false`, `skipValues: [undefined]`)                                                                                                                                                                                    | `Uint8Array`                                             | rmp-serde with the same serde visitors as JSON                                                                    |
| N-API objects (reference) | nothing                                                                                                                                                                                                                                             | the JavaScript tree itself (native only)                 | `#[napi(object)]` structs read the tree property by property into owned values, then move into the IR             |

Reference candidates are not eligible for shipping: MessagePack needs a runtime dependency, direct N-API conversion has no WASM equivalent.

Rust code: [`core/spikes/boundary-transfer`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/boundary-transfer) (standalone workspace: `transfer-ir`, `transfer-napi`, `transfer-wasm`). TypeScript code: [`web/spikes/boundary-transfer`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/boundary-transfer) (own `package.json`, mitata and msgpackr as development dependencies).

### Scenarios

| Scenario              | Content                                                                                                                             |
| --------------------- | ----------------------------------------------------------------------------------------------------------------------------------- |
| 1,000 / 100,000 nodes | 100 nodes per page (9 sections × 1 view + 10 texts), 70 % with `className`, 15 % with `style`, German text with umlauts, `h2` roles |
| S2 invoice            | Logo box, sender and address block, 5-column table with 20 rows, totals, footer                                                     |
| S4 table              | 10,000 rows × 5 columns (date, voucher, text, account, amount)                                                                      |
| S12 ledger            | 25,000 rows × 6 columns (≈ 500 pages at 50 rows), header and footer with page/carry-forward placeholders                            |
| S8 batch              | 1,000 different invoices, one boundary crossing per invoice                                                                         |

Generating the application data (rows, texts) is not measured; building the tree from it is.

### What is measured

- **Phases:** `build` (JS tree construction), `encode` (JS), `cross` (hand the payload to Rust without decoding), `decode` (cross + Rust decode + consumer), `e2e` (build + encode + cross + decode + consumer in one go).
- **Consumer:** walks every node, string and number and computes running totals per 50 rows, so no decoding work can be skipped. Its checksum must be identical for all candidates.
- **Correctness gate:** `bun run verify:ir` decodes every scenario in every format on native and WASM, with Node.js and Bun; Rust compares each IR with the JSON result (`PartialEq`). The Rust contract tests decode fixtures written by the JavaScript encoders (escapes, emoji, empty strings, negative amounts, 2^53 − 1) and check that truncated or corrupted binary payloads fail without panicking.
- **Harness:** [mitata](https://github.com/evanwashere/mitata) 1.0.34 `measure()` with warm-up, at least 20 samples and 1 s per benchmark, GC before each benchmark. Separate processes per runtime × backend × candidate, three interleaved rounds (median of the round medians). A **paired** end-to-end benchmark runs all candidates alternately inside one process (rotating order, full GC before each run, two fresh processes per lane) and is the primary basis for the decision rule. Cold runs: 10 fresh processes per configuration (binding load, first and second run). Memory: 3 fresh processes. Payload size, minified encoder bundles (`bun build --minify`, gzip -9) and WASM decoder size (size-optimized builds with one decoder each, minus a decoder-less baseline).

### Machine

| Item         | Value                                                                  |
| ------------ | ---------------------------------------------------------------------- |
| Date         | 30.11.2026                                                             |
| OS           | Windows 11 Pro (10.0.26300)                                            |
| CPU          | Intel Core i7-1255U (2 performance + 8 efficiency cores, 12 threads)   |
| Memory       | 24 GB                                                                  |
| Runtimes     | Node.js 25.8.2, Bun 1.4.5                                              |
| Rust         | 1.99.1, release profile with fat LTO and `codegen-units = 1`           |
| Bindings     | napi 3.16.3 / napi-derive 3.7.2, wasm-bindgen 0.2.130 (`--target web`) |
| Dependencies | serde 1.0.229, serde_json 1.0.154, rmp-serde 1.3.1, msgpackr 2.1.4     |

Caveats: this is a 15 W laptop CPU (2 performance + 8 efficiency cores) and the machine was shared with parallel spike sessions compiling Rust. Benchmark processes were pinned to the performance cores (logical CPUs 0–3) with above-normal priority, but the shared power budget still causes drift (see the spread below). The numbers are **relative** comparisons for this decision, not publishable figures; D-12's dedicated machine should repeat them before any public claim.

## Measurements

All numbers below are from [`results/`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/boundary-transfer/results) (`report.md` has every table, including p95 values). Times cover the whole pipeline up to and including the Rust consumer.

### End to end, paired (primary)

Median of the per-trial ratios against a (lower is better); the first column is a's median time. Between 24 and 300 trials per scenario and lane, in two processes each. Interquartile ranges of the ratios are mostly within ±0.06. **Bold** marks the fastest shippable candidate. S2 is left out here because a forced GC before a 0.1 ms run dominates the result; see [small documents](#small-documents-s2).

Node.js native:

| Scenario      | a (ms) |   a′ |        b |        c | MessagePack | N-API objects |
| ------------- | -----: | ---: | -------: | -------: | ----------: | ------------: |
| 1,000 nodes   |   0.62 | 0.95 |     1.00 | **0.70** |        1.32 |          2.12 |
| 100,000 nodes |   62.2 | 0.88 |     0.98 | **0.52** |        1.12 |          2.37 |
| S4 table      |   6.83 | 0.85 | **0.54** |     0.70 |        0.75 |          1.01 |
| S12 ledger    |   19.5 | 0.89 | **0.52** |     0.68 |        0.74 |          0.98 |
| S8 batch      |   23.0 | 0.89 |     0.95 | **0.58** |        1.06 |          1.90 |

Bun native:

| Scenario      | a (ms) |   a′ |        b |        c | MessagePack | N-API objects |
| ------------- | -----: | ---: | -------: | -------: | ----------: | ------------: |
| 1,000 nodes   |   0.35 | 1.07 |     1.02 | **0.83** |        1.45 |          2.15 |
| 100,000 nodes |   44.2 | 1.02 |     1.01 | **0.77** |        1.23 |          2.01 |
| S4 table      |   3.50 | 1.03 | **0.98** |     1.12 |        0.97 |          1.09 |
| S12 ledger    |   11.7 | 0.99 | **0.92** |     1.08 |        0.91 |          1.02 |
| S8 batch      |   17.0 | 1.02 |     0.96 | **0.73** |        1.02 |          1.49 |

Node.js WASM:

| Scenario      | a (ms) |   a′ |        b |        c | MessagePack |
| ------------- | -----: | ---: | -------: | -------: | ----------: |
| 1,000 nodes   |   0.58 | 1.09 |     1.02 | **0.80** |        1.41 |
| 100,000 nodes |   52.2 | 1.11 |     1.00 | **0.65** |        1.35 |
| S4 table      |   5.68 | 1.06 | **0.69** |     0.98 |        0.90 |
| S12 ledger    |   17.4 | 1.06 | **0.63** |     0.86 |        0.85 |
| S8 batch      |   21.1 | 1.00 |     1.00 | **0.65** |        1.13 |

Bun WASM:

| Scenario      |   a (ms) |   a′ |    b |        c | MessagePack |
| ------------- | -------: | ---: | ---: | -------: | ----------: |
| 1,000 nodes   |     0.36 | 1.09 | 1.03 | **0.81** |        1.39 |
| 100,000 nodes |     42.6 | 1.13 | 1.02 | **0.79** |        1.29 |
| S4 table      | **3.03** | 1.14 | 1.15 |     1.45 |        1.15 |
| S12 ledger    | **10.4** | 1.09 | 1.03 |     1.26 |        1.02 |
| S8 batch      |     18.2 | 1.00 | 0.94 | **0.72** |        0.96 |

### Decision rule applied

Fastest shippable candidate per lane on the large documents; in parentheses the binary IR's advantage over the best JSON-based candidate (positive = c faster). Candidates within 10 % of the fastest are listed together.

| Scenario      | Node.js native | Bun native         | Node.js WASM | Bun WASM           |
| ------------- | -------------- | ------------------ | ------------ | ------------------ |
| 100,000 nodes | c (+42 %)      | c (+23 %)          | c (+35 %)    | c (+21 %)          |
| S4 table      | b (c −30 %)    | b, a, a′ (c −15 %) | b (c −42 %)  | a (c −45 %)        |
| S12 ledger    | b (c −30 %)    | b, a, a′ (c −17 %) | b (c −35 %)  | a, a′, b (c −26 %) |
| S8 batch      | c (+34 %)      | c (+24 %)          | c (+35 %)    | c (+24 %)          |

The separate-process medians point the same way where differences are large. Their round-to-round spread (median 35 %, 90th percentile 121 % over 660 measurements) is too high for a 10 % or 20 % threshold, which is why the paired run decides.

### Where the time goes

Separate processes, median ms; `decode` includes the crossing.

| Scenario, lane                | Candidate     | build | encode | cross | decode |  e2e |
| ----------------------------- | ------------- | ----: | -----: | ----: | -----: | ---: |
| 100,000 nodes, Node.js native | a JSON        |  1.24 |   27.5 |  12.8 |   34.6 | 62.9 |
|                               | a′ JSON bytes |  1.42 |   29.3 | 0.000 |   26.7 | 58.5 |
|                               | b             |  1.41 |   26.0 |  12.8 |   37.2 | 67.0 |
|                               | c binary      |  1.35 |   21.6 | 0.000 |   19.8 | 45.2 |
|                               | N-API objects |  1.40 |      – |   136 |    146 |  157 |
| 100,000 nodes, Bun native     | a JSON        |  0.93 |   12.2 |  6.83 |   27.9 | 41.0 |
|                               | c binary      |  1.10 |   32.8 | 0.000 |   18.2 | 55.2 |
| 100,000 nodes, Node.js WASM   | a JSON        |  1.21 |   24.8 |  2.11 |   21.7 | 51.5 |
|                               | a′ JSON bytes |  1.25 |   28.5 |  0.84 |   26.8 | 55.2 |
|                               | c binary      |  1.47 |   20.4 |  0.34 |   18.7 | 41.2 |
| S12 ledger, Node.js native    | a JSON        |  2.44 |   9.45 |  4.36 |   7.04 | 19.8 |
|                               | a′ JSON bytes |  2.48 |   11.0 | 0.000 |   4.19 | 22.4 |
|                               | b             |  2.80 |   5.86 | 0.001 |   3.25 | 12.7 |
|                               | c binary      |  3.64 |   8.98 | 0.000 |   4.21 | 18.0 |
| S12 ledger, Bun native        | a JSON        |  0.67 |   4.17 |  1.28 |   4.77 | 10.5 |
|                               | b             |  0.72 |   11.3 | 0.000 |   4.16 | 16.8 |
|                               | c binary      |  0.71 |   12.6 | 0.000 |   4.67 | 28.1 |

Main-thread share, native, ms: build + encode + cross run on the JavaScript thread, while Rust decoding can move to the engine's thread pool once the payload is owned.

| Scenario      | Lane    |    a |   a′ |    b |    c |
| ------------- | ------- | ---: | ---: | ---: | ---: |
| 100,000 nodes | Node.js | 41.6 | 30.8 | 40.3 | 22.9 |
| 100,000 nodes | Bun     | 20.0 | 17.6 | 27.1 | 33.9 |
| S12 ledger    | Node.js | 16.3 | 13.5 |  8.7 | 12.6 |
| S12 ledger    | Bun     |  6.1 |  5.9 | 12.0 | 13.3 |
| S8 batch      | Node.js | 14.2 | 12.5 | 15.3 |  9.7 |
| S8 batch      | Bun     |  8.3 |  8.1 | 11.5 | 10.0 |

### Small documents (S2)

Separate processes, median µs per invoice:

| Lane           |    a |   a′ |    b |    c | MessagePack |
| -------------- | ---: | ---: | ---: | ---: | ----------: |
| Node.js native | 20.8 | 20.3 | 21.4 | 11.8 |        21.9 |
| Bun native     | 14.4 | 15.3 | 20.0 | 12.6 |        16.7 |
| Node.js WASM   | 22.8 | 17.7 | 18.9 | 15.4 |        28.6 |
| Bun WASM       | 15.1 | 15.5 | 16.9 | 12.3 |        17.4 |

### Payload size

| Scenario                  |   a / a′ |        b |        c | MessagePack |
| ------------------------- | -------: | -------: | -------: | ----------: |
| 1,000 nodes               |  112 KiB |  112 KiB | 71.8 KiB |    99.5 KiB |
| 100,000 nodes             | 11.0 MiB | 11.0 MiB | 7.08 MiB |    9.79 MiB |
| S2 invoice                |  2.6 KiB |  2.8 KiB |  2.0 KiB |     2.0 KiB |
| S4 table                  |  935 KiB | 1005 KiB |  988 KiB |     846 KiB |
| S12 ledger                | 2.39 MiB | 2.64 MiB | 2.62 MiB |    2.13 MiB |
| S8 batch (1,000 in total) | 2.56 MiB | 2.83 MiB | 2.05 MiB |    2.05 MiB |

b and c are slightly larger than JSON for tables: an amount takes 8 bytes as `f64` and a text cell 4 bytes of offset, against about 7 digits plus comma and 3 bytes of quotes and comma in JSON. Size was not the bottleneck anywhere.

### Memory

Node.js native, highest `heapUsed + arrayBuffers` above a post-GC baseline while encoding and decoding, MiB (live tree in parentheses). Reusable encoder buffers are allocated during warm-up and are part of the baseline.

| Scenario      |          a |   a′ |    b |    c | MessagePack | N-API objects |
| ------------- | ---------: | ---: | ---: | ---: | ----------: | ------------: |
| 100,000 nodes | 18.7 (7.9) | 18.7 | 18.7 | 21.7 |        27.9 |           7.9 |
| S4 table      |  2.2 (0.4) |  2.2 |  3.9 |  6.6 |         0.4 |           0.4 |
| S12 ledger    |  5.8 (1.1) |  5.8 | 10.7 | 16.8 |         1.1 |           1.1 |
| S8 batch      | 10.0 (4.1) | 10.2 | 14.5 | 16.3 |        12.7 |           4.8 |

WASM linear memory after the run (Node.js; it never shrinks), MiB:

| Scenario      |    a |   a′ |    b |    c | MessagePack |
| ------------- | ---: | ---: | ---: | ---: | ----------: |
| 100,000 nodes | 44.4 | 18.6 | 44.4 | 12.9 |        15.3 |
| S4 table      |  4.7 |  2.9 |  2.8 |  2.8 |         2.4 |
| S12 ledger    | 10.5 |  5.7 |  6.1 |  6.1 |         4.8 |

Bun's `process.memoryUsage()` did not reflect JSC heap growth (deltas stayed at 0), so Bun JS heap numbers are omitted; [06](../06-performance.md#metrics-and-how-to-measure-them) already requires verifying Bun's equivalence.

### Cold runs

Median of 10 fresh processes for S12: binding load / first run / second run, ms.

| Lane           | a                  | a′                 | b                  | c                  |
| -------------- | ------------------ | ------------------ | ------------------ | ------------------ |
| Node.js native | 1.77 / 23.9 / 19.0 | 1.64 / 22.0 / 16.5 | 1.67 / 14.8 / 11.2 | 1.79 / 22.6 / 17.1 |
| Bun native     | 1.40 / 19.4 / 14.2 | 1.68 / 23.6 / 17.4 | 1.65 / 27.2 / 18.2 | 1.57 / 32.1 / 20.2 |
| Node.js WASM   | 2.87 / 28.4 / 17.9 | 3.42 / 36.3 / 22.2 | 3.05 / 22.7 / 12.6 | 3.06 / 28.9 / 18.5 |
| Bun WASM       | 6.33 / 28.5 / 14.7 | 6.26 / 29.1 / 14.3 | 5.88 / 30.4 / 17.2 | 6.42 / 37.9 / 20.6 |

First runs are 25–95 % slower than second runs for every candidate (JIT warm-up); the custom JavaScript encoders warm up slowest on Bun. For S2, the first run of a, a′, b or c takes 0.4–2.5 ms in every lane.

### Code size

| Candidate   | JS encoder (minified / gzip) | WASM decoder above baseline (raw / gzip) | Hand-written lines (Rust / TS) |
| ----------- | ---------------------------- | ---------------------------------------- | ------------------------------ |
| a JSON      | 64 B / 83 B                  | 102 KiB / 40 KiB                         | ≈ 390 / 4                      |
| b columnar  | 871 B / 522 B                | 107 KiB / 42 KiB                         | a + 105 / 87                   |
| c binary    | 2.2 KiB / 1.0 KiB            | 44 KiB / 18 KiB                          | ≈ 385 / 160                    |
| MessagePack | 41 KiB / 15 KiB (msgpackr)   | 195 KiB / 43 KiB                         | a + 10 / 7                     |

Size-profile builds (`opt-level = "s"`, LTO, name section removed, no `wasm-opt`) with one decoder each; the decoder-less baseline is 16.6 KiB. The JSON decoder size is mostly serde_json, which the engine will likely need for other inputs as well. Rust lines are non-blank, non-comment lines; the serde visitors (≈ 350 lines) are shared by a, b and MessagePack. The native addon with all decoders is 675 KiB.

### Rust JSON parsers

[03 – Technology](../03-technology.md) asks for serde_json against simd-json and sonic-rs. Native only, decode + consumer with the same visitors, median ms (MB/s):

| Input         | serde_json  | sonic-rs    | simd-json  |
| ------------- | ----------- | ----------- | ---------- |
| 100,000 nodes | 18.6 (619)  | 17.6 (655)  | 27.5 (420) |
| S4 table      | 0.79 (1210) | 0.63 (1523) | 1.11 (859) |
| S12 ledger    | 2.65 (947)  | 2.23 (1124) | 4.75 (527) |
| S8 batch      | 6.42 (419)  | 5.91 (455)  | 6.49 (414) |

sonic-rs is 5–26 % faster than serde_json and a drop-in replacement behind the same visitors. simd-json is slower here: it has to build a tape for the whole input before the visitors run.

## Findings

1. **One IR model works.** Every candidate decodes every scenario into an identical Rust IR (`PartialEq`) on native and WASM, with Node.js and Bun. JSON, the columnar channel and MessagePack share the same serde visitors. b adds about 105 Rust and 87 TypeScript lines to a.
2. **Tables: the columnar channel pays off on V8 and is neutral on JSC.** On Node.js, b halves S4 and S12 (0.52–0.69×), because three things disappear: `JSON.stringify` of 25,000 rows, the N-API string conversion, and parsing numbers out of text. On Bun, JSC's `JSON.stringify` is fast enough that b only ties natively (0.92–0.98×) and is slightly slower in WASM (1.03–1.15×). b's JavaScript side (`Array.join`, `TypedArray.set` from arrays) is slower on JSC than on V8.
3. **The binary IR's lead on trees and batches comes mostly from the boundary.** For 100,000 nodes on Node.js native, a spends 27.5 ms in `JSON.stringify` and 12.8 ms converting the string through N-API. c spends 21.6 ms encoding and nothing on the crossing. Rust decoding itself is close: serde_json takes 18.6 ms, the binary decoder 19.8 ms, both including the consumer. On tables c loses to b because it writes and reads a string id for every cell plus a length for every string, while b's column ranges need neither.
4. **N-API strings are the expensive crossing, wasm-bindgen strings are not.** A `String` parameter costs 12.8 ms for 11 MB on Node.js and 6.8 ms on Bun (two N-API calls with transcoding). wasm-bindgen's `&str` costs 2.1 ms, because it calls `encodeInto` directly into linear memory. Pre-encoding the JSON to UTF-8 (a′) removes the native crossing (0.85–0.89× on Node.js native) but adds `encodeInto` and UTF-8 validation in Rust. On Bun a′ is neutral; on WASM it is 6–14 % slower, because the bytes are copied once more.
5. **WASM memory: `&str` over-allocates.** For non-ASCII text, wasm-bindgen reserves 3 bytes per UTF-16 unit before it shrinks the allocation. So 11 MB of JSON grew linear memory to 44 MiB (a, b), against 18.6 MiB with pre-encoded bytes (a′) and 12.9 MiB for c. Linear memory never shrinks, which matters for the 128 MB isolate limit on Cloudflare Workers.
6. **Custom encoders allocate more JavaScript memory for tables.** S12 on Node.js peaks at 5.8 MiB for JSON, 10.7 MiB for b and 16.8 MiB for c (joined strings, offset and number arrays, string table).
7. **Small documents:** every candidate takes 12–23 µs per invoice. c is fastest at about 12 µs; b has a small fixed overhead (finding tables, typed arrays) that does not pay off for 20 rows.
8. **The references confirm their rejection.** Direct N-API object conversion is 2–2.4× slower than JSON on node trees (thousands of property lookups) and only matches JSON on tables. MessagePack via msgpackr encodes trees more slowly than `JSON.stringify` (1.1–1.45× end to end) and adds a 41 KiB dependency.
9. **Correctness details found on the way:**
    - msgpackr writes integers above 2^32 as `float64`, so the decoder now accepts integral floats within ±2^53 (found by the 2^53 − 1 fixture).
    - `#[serde(tag = "t")]` would buffer every node. The hand-written visitors instead require `t` as the first key, which our encoder guarantees but hand-written IR might not.
    - Joining strings for one `encodeInto` call can merge a lone high surrogate at the end of one cell with a low surrogate at the start of the next. Rust rejects such an offset (tested).
    - Only JSON strings with escapes are copied; all others are borrowed (tested).
10. **sonic-rs** is 5–26 % faster than serde_json behind the same visitors; simd-json is slower. Switching is a local change, worth doing only once Rust-side JSON decoding shows up in real renders.

## Recommendation

**b: JSON for the structure plus the columnar channel for `Table data`, behind one IR model and one decoder interface.**

1. The structure stays `JSON.stringify` of the IR objects produced by the JSX runtime, decoded by serde visitors with borrowed strings (`t` first).
2. `Table data` columns travel in the columnar channel, referenced from the JSON as `{at, len}`:
    - text cells as one UTF-8 buffer (a single `encodeInto`) with UTF-16 end offsets;
    - integer minor units in one `Float64Array`.

    Assets keep travelling as separate buffers, as planned.

3. The JSON travels as UTF-8 bytes (the a′ transport) on WASM, where it halves linear-memory growth. Natively, decide in Phase 1: re-measure Node.js (11–15 % faster here) with a SIMD UTF-8 validator. This is a binding detail, not an architecture decision.
4. The binary IR stays the documented upgrade path for the structure channel, combined with b's columnar layout instead of per-cell string ids. Re-measure S8, S11 and S12 with the real pipeline in Phase 4. Switch when boundary transfer exceeds about 5 % of end-to-end render time or the S13 event-loop budget.

Reasons:

- **The decision rule has no single winner.** No candidate is within 10 % of the fastest in every scenario. c clears the 20 % bar for node trees and batches in all lanes, but it is 15–45 % slower than b on the table documents. Those are the main focus (large business documents, [06](../06-performance.md)), so adopting c as is would slow down the most important scenario.
- **b is the fastest or tied-fastest option on S4 and S12 in three of four lanes** (Bun WASM: within 3–15 % of plain JSON). It costs about 105 Rust and 87 TypeScript lines on top of JSON and reuses its decoder.
- **The gap to c elsewhere is small in absolute terms:** about 30 ms for 100,000 nodes and about 10 µs per invoice. Shaping, layout and PDF writing do not exist yet, so their share is unknown. If an invoice render takes 1 ms (an assumption, not a measurement), the per-invoice gap is about 1 % of the render.
- **Simplicity and DX:** JSON stays debuggable (print the payload) and matches the IR contract in [04](../04-architecture.md#document-ir-the-contract): JSON-compatible, Rust serde types authoritative, generated TypeScript types, JSON fixtures. c would need its own format specification, versioning, dump tool and fuzzing.
- **One path for native and WASM;** only the string transport differs (point 3).

## Risks and open points

- **Measurement quality.** A shared 15 W laptop with parallel builds. The paired ratios are stable (interquartile ranges mostly ±0.06), but absolute numbers are not publishable. Windows only: Linux and macOS, other V8/JSC versions and server CPUs were not measured. The dedicated benchmark machine (D-12) should repeat the paired run before Phase 4 sets budgets.
- **Bun:** b gives no gain on JSC. JSC-specific tuning of its encoder (loops instead of `TypedArray.set`, avoiding `Array.join`) was not explored.
- **Key order:** a node's `t` must come first. If raw IR becomes public input, add a buffering fallback or document the rule.
- **Lone surrogates:** the encoder should check `String.prototype.isWellFormed()` on text cells and encode malformed cells separately (or replace them), instead of failing the render.
- **Async renders:** typed-array slices are only valid during the synchronous call. The async path must copy the channel buffers (a `memcpy`, well under 1 ms for S12) or hold N-API references. The JSON string is already owned.
- **JavaScript heap:** b allocates more transient memory than `JSON.stringify` for tables. Watch peak RSS in the S12 budget.
- **S2 in the paired run** is dominated by the forced GC before each 0.1 ms run. Small-document conclusions use S8 and the separate-process S2 numbers.
- **Upgrade trigger:** the switch to binary depends on Phase 4 measurements of the full pipeline. Until then, no binary code ships.
- **Spike code** was deleted at the decision gate. Phase 1 implements the visitor and channel designs in `rentnerpdf::ir`.

## Reproduce

```sh
cd web/spikes/boundary-transfer
bun install
bun run build        # needs wasm-bindgen 0.2.130 on PATH or in WASM_BINDGEN
bun run verify:ir    # correctness gate (Bun and Node.js)
bun run bench        # all measurements, about 1.5 hours; parts: bun src/bench/run.ts paired
                     # on hybrid CPUs, pin the runner to performance cores (children inherit it)
bun run report       # results/report.md from results/*.json
bun run check        # typecheck, oxlint, bun fmt
cd ../../../core/spikes/boundary-transfer
cargo fmt --all --check && cargo clippy --locked --workspace --all-targets && cargo test --locked --workspace
```

Raw results: [`web/spikes/boundary-transfer/results`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/boundary-transfer/results). Build output stays in `core/target/spikes/boundary-transfer`.
