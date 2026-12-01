# 06 – Performance strategy and benchmark system

Status: **Accepted (30.11.2026)**, scenarios extended for the maintainer's focus areas; the benchmark machine is still open. Decisions: D-12 (benchmark infrastructure), D-13 (performance budgets).

Rule zero: **no performance claim without a published, reproducible measurement.** The README and website only quote numbers from the benchmark system described here, with date, versions and hardware.

Rule one: **performance must not cost developer experience.** The fast path is the documented path (JSX/React + `className`). If a DX feature has a measurable cost (for example the React path), the cost is measured, published and reduced in the engine – not pushed onto users through a second, uglier API.

Focus areas set by the maintainer (30.11.2026): **large business documents, parallel mass generation, event-loop blocking and peak RAM.** Every public report leads with these four.

## Where time and memory go in a PDF engine

Optimizing blindly is pointless. A typical high-level render spends time in these phases (relative weights must be measured in Phase 0, these are hypotheses):

| Phase                  | Typical cost driver                                                          | Strategy                                                                                                                                                                          |
| ---------------------- | ---------------------------------------------------------------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| JS tree construction   | Object allocation in JS, JSX evaluation, React static rendering (React path) | Lean element objects, no per-node classes, no validation in JS; data-driven tables instead of thousands of row elements                                                           |
| Boundary crossing      | Serializing the IR, copying assets                                           | One crossing per document; assets as separate buffers referenced by ID; JSON vs columnar data channel vs binary measured in Spike C                                               |
| Resolve                | Style resolution, `className` parsing, theme lookup, font matching           | Interned strings, cached parsed `className` strings and resolved styles per engine                                                                                                |
| Text shaping           | HarfBuzz-class shaping per run                                               | Shaping cache keyed by (font, size, features, script, text); shape paragraphs in parallel before pagination (shaping does not depend on available width)                          |
| Line breaking + layout | Width-dependent measurement, flex/grid solving                               | Measure caches, arena allocation, no allocation in hot loops                                                                                                                      |
| Pagination             | Fragmenting flows/tables across pages                                        | Linear algorithm with continuation state; no re-layout of placed content                                                                                                          |
| Fonts                  | Parsing, subsetting, embedding                                               | Zero-copy parsing, one subset per font per document, subsetting in parallel                                                                                                       |
| Images                 | Decoding, re-encoding, compression                                           | JPEG passthrough (krilla), PNG passthrough (krilla `main`), content-hash cache across renders, optional downsampling (`maxDpi`, `fast_image_resize` with SIMD incl. WASM SIMD128) |
| Serialization          | Content streams, compression                                                 | Parallel stream compression (krilla `rayon` feature), zlib-rs backend, configurable level (upstream contribution; fixed level 6 today), preallocated output buffer                |

## Architecture-level performance decisions

1. **Single crossing, bytes out.** `render()` returns a `Uint8Array` backed by the Rust allocation (native: no copy; WASM: one unavoidable copy out of linear memory).
2. **Engine-scoped caches.** Fonts, shaped runs, images and styles live in a long-lived `Engine`. Documentation states plainly: create one engine per process, not one per request.
3. **Parallelism where it is real.** Intra-document: parallel shaping, font subsetting, image processing and stream compression. Inter-document: `renderMany()` schedules documents on an engine-owned thread pool. Pagination itself stays sequential (inherently ordered) but cheap.
4. **No event-loop blocking.** Native renders run off the main thread; the engine-owned pool prevents oversubscription between the libuv threadpool and the Rust pool.
5. **Lean binaries.** LTO, `codegen-units = 1`, stripped symbols, measured allocator choice (system vs mimalloc) per platform. For WASM: the same LTO build without the name section (`opt-level = "s"`/`"z"` cost too much render speed, `wasm-opt` did not shrink the compressed module; [measurements](04-architecture.md#d-06--bindings-and-boundary-transfer)), and a binary-size budget tracked in CI.
6. **Cold start matters.** No global initialization, lazy font parsing, no large data tables loaded eagerly. Cold start (process start → first PDF) is a first-class benchmark metric because serverless users pay it on every cold invocation.

## Benchmark system

### Scenarios

Each scenario is defined once as data (content, fonts, images) and implemented per library through a small adapter. Adapters must produce **equivalent output** (see fairness rules).

| ID  | Scenario                                                                                                                                             | Primary metrics                                                                                          |
| --- | ---------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| S1  | Hello world, one page                                                                                                                                | Cold start, warm latency, binary/install size                                                            |
| S2  | One-page invoice (logo, address block, 20-row table, footer)                                                                                         | Warm latency, throughput                                                                                 |
| S3  | 100-page text report (headings, paragraphs, page numbers)                                                                                            | Latency, peak RSS                                                                                        |
| S4  | Multi-page table, 10,000 rows, repeated header, zebra rows                                                                                           | Latency, peak RSS, file size                                                                             |
| S5  | Image-heavy: 50 JPEGs + 20 PNGs with alpha                                                                                                           | Latency, file size, peak RSS                                                                             |
| S6  | Typography: Latin + Arabic + CJK + emoji, hyphenation                                                                                                | Latency, correctness gate (text extraction)                                                              |
| S7  | SVG charts (20 charts)                                                                                                                               | Latency, file size                                                                                       |
| S8  | **Mass generation:** batches of 1,000 and 10,000 invoices                                                                                            | Throughput (docs/s), CPU time per doc, peak RSS over the batch, scaling efficiency at 1/2/4/8/16 threads |
| S9  | Concurrency: N parallel `render()` calls (N = 1, 4, 16, 64)                                                                                          | Throughput scaling, p50/p99 latency, peak RSS                                                            |
| S10 | Native vs WASM (same scenarios)                                                                                                                      | Relative cost of WASM, WASM linear-memory peak                                                           |
| S11 | Very large document: 5,000 pages                                                                                                                     | Peak RSS, time, stability                                                                                |
| S12 | **Large business document:** 500-page account statement/ledger (~25,000 rows), repeated headers, running totals ("Übertrag"), page x of y            | Time, peak RSS, JS heap peak, file size                                                                  |
| S13 | **Event-loop blocking under load:** HTTP server (Node `http` and `Bun.serve`) renders S2 invoices at fixed concurrency while a probe calls `/health` | Event-loop delay (p50/p99/max), `/health` p99 latency, PDF throughput                                    |
| S14 | **DX path cost:** S2, S4 and S12 written with factories, own JSX runtime and React (`react-dom/static`)                                              | Overhead of each authoring path, JS heap peak                                                            |

### Libraries

PDFKit, jsPDF, pdfmake, React-PDF, pdf-lib (where its low-level model can express the scenario), and the newer engines identified in [02 – Market](02-market.md). Typst (via its JS bindings or CLI) serves as a high-performance reference, clearly labeled as a different category.

### Fairness rules

1. **Equivalent output, verified automatically.** Every result passes a correctness gate before it counts: page count, extracted text similarity, embedded fonts (no base-14 shortcut where we embed fonts), images present, file opens in qpdf without errors.
2. **Same inputs.** Same font files, same images, same compression intent. If a library cannot do something (for example complex shaping), the scenario is marked "not supported" rather than run with a simpler variant.
3. **Idiomatic usage.** Each adapter follows the library's documented best practice (for example warm instances, preloaded fonts). RentnerPDF uses its documented JSX/React + `className` API, never hand-written IR. Adapters are reviewed publicly; competitor maintainers are invited to improve them.
4. **Fair parallelism.** In mass-generation scenarios, pure-JS libraries also run in their best parallel setup (a `worker_threads` pool with one worker per core), not single-threaded. Results are reported per core count.
5. **Separate processes.** Every library runs in its own process to avoid JIT/GC cross-talk; cold start runs spawn fresh processes.
6. **Statistics, not anecdotes.** Warm-up runs, many iterations, median and p95, confidence intervals; raw data published as JSON.
7. **Pinned versions and environment.** Exact library versions, runtime versions, OS, CPU model, core count and memory are recorded with every result.
8. **Show losses.** Results where RentnerPDF is slower or larger are published just as prominently.

### Metrics and how to measure them

| Metric                      | Method                                                                                                                                                                                                                                       |
| --------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Wall time                   | High-resolution timers around `render` in a warm process (mitata: runs in Bun, Node and Deno, forces GC between benchmarks, guards against dead-code elimination)                                                                            |
| Cold start                  | hyperfine spawning `bun run scenario.ts` / `node scenario.mjs` with warm-up runs                                                                                                                                                             |
| CPU time                    | `process.cpuUsage()` deltas / `getrusage` in the child process (includes worker threads)                                                                                                                                                     |
| Peak RSS                    | Child-process `process.resourceUsage().maxRSS` (libuv normalizes it to KiB on Linux, macOS and Windows), cross-checked with `/usr/bin/time -v` (Linux) and `-l` (macOS). Bun's equivalence must be verified before Bun numbers are published |
| JS heap and external memory | Sampled `process.memoryUsage()` (heap used, external, array buffers) during the run; peak reported separately from RSS                                                                                                                       |
| WASM memory                 | Linear memory size after each render (it never shrinks)                                                                                                                                                                                      |
| Event-loop delay            | `perf_hooks.monitorEventLoopDelay()` histogram in Node; Bun support to verify, otherwise a timer-drift probe (1 ms interval, measured lateness) used identically for all runtimes                                                            |
| Server responsiveness       | Load generator (for example oha or autocannon) against `/health` while PDFs render; p99 latency                                                                                                                                              |
| Throughput                  | Documents per second over a fixed batch, single and multi-threaded                                                                                                                                                                           |
| File size                   | Output bytes, plus breakdown (fonts/images/content) via a PDF inspector                                                                                                                                                                      |
| Install size                | Installed size of the package plus the platform binary for each OS                                                                                                                                                                           |

### D-12 – Benchmark infrastructure

| Option                                                                                                                                                 | Pros                                                       | Cons                                                                   |
| ------------------------------------------------------------------------------------------------------------------------------------------------------ | ---------------------------------------------------------- | ---------------------------------------------------------------------- |
| A. GitHub-hosted runners only                                                                                                                          | Free, simple, reproducible by anyone                       | Noisy neighbors: walltime variance makes small differences meaningless |
| B. Dedicated bare-metal or fixed cloud machine for public numbers + CI regression tracking with an instruction-counting service (for example CodSpeed) | Stable public numbers, deterministic PR regression signals | Machine cost/maintenance; service dependency                           |
| C. Only local developer machines                                                                                                                       | Zero cost                                                  | Not reproducible, not credible                                         |

**Recommendation:** B. PR-level regression tracking with CodSpeed's CPU simulation (instruction counts with a cache model, deterministic, free credits for OSI-licensed non-commercial projects) for Rust benchmarks written with divan, plus its Node integration (tinybench/vitest) for the binding layer. Syscalls are excluded from the simulation, so I/O-heavy effects and multithreaded scaling still need the dedicated machine. Public comparison numbers come from that machine with documented specs, re-run for every minor release. Everyone can reproduce locally with `bun run bench:install && bun run bench --scenario s2`.

### D-13 – Performance budgets

After Phase 0 establishes baselines, CI enforces budgets for selected metrics (for example S1 warm latency, S2 throughput, S12 peak RSS, S13 event-loop delay p99, S14 React-path overhead, WASM binary size, native binary size). A budget failure blocks the PR unless the regression is accepted explicitly with a justification in the PR. No absolute budget numbers are set before measurements exist.

### Publication

- `benchmarks/` directory in this repository with its own `package.json` (competitor libraries stay out of the main package's dependencies), scenario data, adapters, runner and report generator. Phase 0 built it for S1/S2 with React-PDF and pdfmake ([usage and method](../../benchmarks/README.md)); further scenarios and libraries are added as the engine grows.
- Results page on the documentation site with charts, methodology, raw JSON downloads and a changelog of methodology changes.
- Each published result links the exact commit of the benchmark code that produced it.
