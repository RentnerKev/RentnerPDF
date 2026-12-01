# 06 – Performance strategy and benchmark system

Status: **Accepted (30.11.2026)**, scenarios extended for the maintainer's focus areas; the benchmark machine is still open. Decisions: D-12 (benchmark infrastructure), D-13 (performance budgets). Phase 4 round 1 (01.12.2026): S8–S11 and S13 implemented, the budget check and the report workflow in place, a preliminary hosted-runner report in [benchmarks.md](../benchmarks.md). Maintainer decision (01.12.2026): the benchmark report, CI budgets and the profiling pass (S8, S12, S13, peak RAM, allocation audit, allocator choice) move to the end, after Phase 6 and before Phase 7; the Phase 4 exit is checked then. Until then both workflows run on demand only.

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

Implemented in the harness (Phase 4 round 1, details in the [harness README](../../benchmarks/README.md)): S1–S5, S8–S14 except S6 and S7. How the load scenarios realize the table:

- **S8:** distinct invoices in the S2 layout (number, customer, quantities and prices per index); 1,000 invoices at 1, 2, 4, 8 and 16 workers for the scaling curve, 10,000 with one worker per logical core. React-PDF, pdfmake and the WebAssembly engine run in a `worker_threads` pool with one engine per worker (rule 4); the native engine keeps that many `render()` calls in flight on one engine, which renders off the event loop. Moving it to `renderMany()` is a follow-up. Every output gets a cheap PDF check; the first and last invoice of each batch pass the gate.
- **S9:** the S2 invoice with N calls in flight in one process, no worker pools for any library.
- **S10:** no scenario of its own: the variant `rentnerpdf-wasm` runs every scenario, and the report compares it with the native engine, plus the WebAssembly linear memory after the last render.
- **S11:** the S3 report at 5,000 pages; crashes and out-of-memory are reported with their message (stability). On Linux the harness stops a child at three quarters of the machine's memory.
- **S13:** 8 `/invoice` requests in flight for 10 s against `node:http` (Node.js) or `Bun.serve` (Bun), a `/health` probe every 10 ms; the server measures a 1 ms timer-drift probe in every runtime and `monitorEventLoopDelay` on Node.js. Bun implements `monitorEventLoopDelay` too, but its numbers are not verified against Node's, so the drift probe compares runtimes. The React path also runs S13.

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

**Status (01.12.2026):** the machine of option B does not exist yet, and CodSpeed needs an account the maintainer has to create. Until then the [report](../benchmarks.md) comes from GitHub-hosted runners (option A, labelled as such), and the budgets of D-13 use metrics that stay stable there. The current report is preliminary; the final numbers are measured before the release candidate.

**Recommendation:** B. PR-level regression tracking with CodSpeed's CPU simulation (instruction counts with a cache model, deterministic, free credits for OSI-licensed non-commercial projects) for Rust benchmarks written with divan, plus its Node integration (tinybench/vitest) for the binding layer. Syscalls are excluded from the simulation, so I/O-heavy effects and multithreaded scaling still need the dedicated machine. Public comparison numbers come from that machine with documented specs, re-run for every minor release. Everyone can reproduce locally with `bun run bench:install && bun run bench --scenario s2`.

### D-13 – Performance budgets

After Phase 0 establishes baselines, CI enforces budgets for selected metrics (for example S1 warm latency, S2 throughput, S12 peak RSS, S13 event-loop delay p99, S14 React-path overhead, WASM binary size, native binary size). A budget failure blocks the PR unless the regression is accepted explicitly with a justification in the PR. No absolute budget numbers are set before measurements exist.

**Implementation (Phase 4 round 1, 01.12.2026).** The budgets live in [`benchmarks/budgets.json`](../../benchmarks/budgets.json); `bun run bench:budgets` measures them and the `Performance` workflow checks them ([automation](../../.github/AUTOMATION.md)). Until the measuring phase after Phase 6 the workflow runs on demand only (maintainer decision, 01.12.2026); then it runs on every pull request and main push again, with baselines measured anew. Policy:

- **Only metrics that hosted runners measure stably.** Absolute wall times move by tens of percent between runner machines, so no budget uses them directly. Sizes are deterministic per commit and platform; peak RSS and the V8 heap of one render depend on the code, not the machine's speed; time budgets are ratios of two libraries or two authoring paths measured back to back on the same runner, so the machine's speed cancels out; the event-loop budget is an absolute bound far above RentnerPDF's measured value and far below a blocking library's.
- **Median of three harness repeats** per budget (binary sizes once), each repeat a fresh process per library, all on Node.js 24. Heap peaks take the minimum instead: a garbage collection that runs late only ever raises them.
- **Limits:** a baseline with a relative tolerance, or an absolute `max`. Each tolerance is at least twice the range of the run results in the variance runs (largest minus smallest over the median; table below). With 3–8 runs a range covers about two to three standard deviations, so a limit sits four to six of them above the baseline: a budget fails on a real regression, not on a noisy runner. The time ratios end up as coarse guards against large slowdowns.
- **Platforms:** Linux and Windows each check the budgets whose variance there allows it (table below). The WebAssembly module is the same on every platform, so its sizes are checked on Linux.
- **Loosening is a regression too.** A raised baseline, tolerance or `max`, or a removed budget, compared with `budgets.json` on the base branch, needs the same acceptance as a failing budget.

**Budgets and the variance behind them** (01.12.2026: 5 runs on GitHub-hosted Linux runners and 3 on Windows runners before the engine thread pool landed (#36), 3 + 3 after it, each with 3 repeats; the baselines come from the runs after it, the exact numbers and ranges are in `budgets.json`):

| Budget                                   | Linux limit     | Windows limit   | Range of the runs (Linux / Windows)                                   |
| ---------------------------------------- | --------------- | --------------- | --------------------------------------------------------------------- |
| Native binary size                       | baseline + 2 %  | baseline + 2 %  | none: identical per commit                                            |
| WebAssembly module, raw and gzip         | baseline + 2 %  | – (same module) | none                                                                  |
| S2 peak RSS (Node.js)                    | baseline + 5 %  | baseline + 5 %  | 0.5 % / 0.2–0.4 %                                                     |
| S12 peak RSS (Node.js)                   | baseline + 10 % | baseline + 12 % | 1.3–3.0 % / 0.1–5.3 %                                                 |
| S2 render heap (minimum of the repeats)  | baseline + 5 %  | baseline + 5 %  | under 0.5 %                                                           |
| S12 render heap (minimum of the repeats) | baseline + 60 % | baseline + 60 % | bimodal: 7.5 or 10.0–10.8 MiB, depending on garbage-collection timing |
| S13 timer drift p99, RentnerPDF          | max 6 ms        | max 8 ms        | single values 2.1–3.4 ms / 2.7–3.8 ms                                 |
| S13 `monitorEventLoopDelay` p99          | max 8 ms        | max 9 ms        | 3.1–4.4 ms / 3.7–4.8 ms                                               |
| S14 React over factories (S2)            | baseline + 15 % | –               | 2.0–4.3 % / 10 %, single values up to 1.31×                           |
| S2 time over pdfmake's                   | baseline + 55 % | baseline + 25 % | 12–26 % / 3–12 %                                                      |
| S4 time over pdfmake's                   | –               | baseline + 35 % | 24 % / 3–15 %                                                         |

Absolute times are not budgeted: RentnerPDF's S2 median moved between 2.1 and 3.4 ms across Linux runners, and even RentnerPDF's own S12/S2 ratio moved by 33 %. Linux runners differed more than Windows runners in these runs, so the S4 ratio is checked on Windows only; the S14 ratio is checked on Linux only. Fine-grained time regressions (a few percent) need the instruction counts or the dedicated machine of D-12.

**How to accept a regression.** When a change is worth its cost (a feature that needs a bigger binary, a cache that trades memory for speed), a maintainer:

1. adds the `performance-regression-accepted` label to the pull request;
2. adds one line per failing or loosened budget to the PR body, `Performance-Regression-Accepted: <budget id>: <justification>` (at least 12 characters, no placeholder);
3. updates the baseline in `budgets.json` in the same pull request, from the `budgets-<os>-attempt-<n>` artifact of the failing run: `bun run bench:budgets --from <measurements.json> --update`, so later pull requests compare against the new value.

The label and body changes re-run the check, which then reports the budget as "accepted" with its justification in the job summary. A dependency update that moves a ratio budget (for example a faster pdfmake) is accepted the same way. Without the label, a justification line does nothing; the label alone does not accept a budget either.

### Publication

- `benchmarks/` directory in this repository with its own `package.json` (competitor libraries stay out of the main package's dependencies), scenario data, adapters, runner and report generator. Phase 0 built it for S1/S2 with React-PDF and pdfmake ([usage and method](../../benchmarks/README.md)); further scenarios and libraries are added as the engine grows.
- Results page on the documentation site with charts, methodology, raw JSON downloads and a changelog of methodology changes. Until the documentation site exists, the results page is the generated [benchmarks.md](../benchmarks.md) with its raw data in [benchmark-results.json](../benchmark-results.json): the `Benchmark report` workflow (on demand, or with the `benchmark-report` label on a pull request; weekly from the measuring phase on) runs every scenario, library and runtime on GitHub-hosted Linux runners, and a maintainer commits the generated files from its artifact. It leads with the four focus areas, lists every case where another library beats RentnerPDF, and is labelled as hosted-runner numbers until the machine of D-12 exists. The report committed in Phase 4 round 1 is preliminary and lacks S4 and S11 (its run was stopped by the maintainer decision).
- Each published result links the exact commit of the benchmark code that produced it.
