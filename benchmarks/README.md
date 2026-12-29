# RentnerPDF benchmarks

The benchmark harness has its own `package.json` to keep competitor libraries out of the product's dependency graph.

| Scenario | Content                                                                        |
| -------- | ------------------------------------------------------------------------------ |
| S1       | Hello world, one page                                                          |
| S2       | One-page invoice: logo, address block, 20-row table, footer with "Page x of y" |
| S3       | 100-page text report: 25 chapters with headed sections                         |
| S4       | Multi-page table: 10,000 rows, repeated header, zebra rows                     |
| S5       | Image catalog: 50 JPEG photos and 20 PNGs with alpha                           |
| S6       | Typography with complex scripts, hyphenation and color emoji                   |
| S7       | SVG charts and clipping                                                        |
| S8       | Mass generation: 1,000 and 10,000 distinct S2 invoices; RentnerPDF e-invoices  |
| S9       | Concurrency: N = 1, 4, 16, 64 parallel `render()` calls of S2                  |
| S10      | Native vs WebAssembly: every scenario on both RentnerPDF engines               |
| S11      | Very large document: the S3 report at 5,000 pages                              |
| S12      | 500-page statement: 24,000 rows with running totals                            |
| S13      | Event-loop blocking: an HTTP server renders S2 while a probe calls `/health`   |
| S14      | Authoring paths: S2, S4 and S12 via factories, JSX and React                   |

Libraries: React-PDF and pdfmake (versions pinned in `package.json`) and RentnerPDF itself. The RentnerPDF adapter loads the package built in this repository (`dist/` and the native binary from `bun run build`); its install size is that build. Like the React-PDF adapter with `createElement`, it uses the documented component API through `jsx()` from `@rentnerkev/pdf/jsx-runtime`, because the harness runs `.ts` files without a JSX transform. Scenarios it cannot render are reported as "not supported" instead of failing. `rentnerpdf-wasm` renders the same components on the WebAssembly engine (`createEngine({ backend: 'wasm' })`, loaded from `web/src/wasm/pkg` after `bun run build:wasm`); it is S10.

S2 prints the same pre-formatted strings in every library: RentnerPDF builds the item table with `Table`, `Row` and `Cell` (relative `fr` column widths, `even:` zebra rows) and uses the font's own line height (`leading-[normal]`) like React-PDF and pdfmake. The footer shows the bank line and "Page 1 of 1" in every library: React-PDF with a fixed `render` text, pdfmake with its `footer` function, RentnerPDF with the `PageNumber`/`TotalPages` placeholders in an absolutely positioned footer.

S5 draws 70 images at 150 × 112.5 pt with a caption, three per row and twelve per A4 page (six pages): 50 landscape photos (baseline JPEG, 320 × 240) and 20 badges with soft alpha edges (RGBA PNG, 240 × 180). The harness draws them procedurally with a fixed seed and encodes them itself (`src/lib/jpeg.ts`, `src/lib/png.ts`), so no binary fixtures are needed; `bun run bench` writes them once to `results/inputs/` before any process is measured, and every library reads the same files. Each adapter passes them the idiomatic way (pdfmake: data URLs in `images`, React-PDF: `{ data, format }`, RentnerPDF: `<Image src={bytes}>`). The correctness gate also counts the image XObjects. RentnerPDF's warm renders reuse the decoded PNGs from its engine-scoped image cache (on by default); its first render shows the cost without the cache.

S4 is a ledger of 10,000 generated bookings (`src/lib/ledger.ts`, fixed seed) in five columns (date, voucher, text, account, amount) in Roboto 8 pt. Every library uses its idiomatic table: RentnerPDF a data-driven `<Table data columns>` whose amounts are integer cents written by the column's number format, pdfmake a `table` with `headerRows: 1` and the layout's `fillColor` for zebra rows, React-PDF rows of `View`s with a `fixed` header row (it has no table component). Rows are 14 pt high in every library (an explicit row height), and a page holds the header and exactly 50 rows with room to spare, so all libraries end at 200 pages even where their text metrics differ slightly. The other libraries print the same amount strings, formatted before rendering. S12-style: 24,000 rows on 500 pages with carried-forward and brought-forward rows ("Übertrag") at every page break; only RentnerPDF has running totals, so pdfmake and React-PDF are reported as not supported. Both scenarios take fewer warm samples (S4: 5, S12: 3), a throughput batch of 5 and 3 documents and at most 3 cold starts, and a child process may run for an hour, so the slowest library finishes; `--quick` renders them once per library, without warm samples, batch or cold starts.

S3 is generated placeholder text (`src/lib/text-report.ts`, fixed seed) in Roboto 10 pt on 14 pt lines. Each chapter starts on a new page and fills about three and a half pages, so every library ends at exactly 100 pages even where its line breaks differ slightly. Every page shows "Page x of y" right-aligned in the bottom margin, its text 805 pt from the top in every library: React-PDF with a fixed `render` text, pdfmake with its `footer` function, RentnerPDF with `Page footer` and the `PageNumber`/`TotalPages` placeholders (its footer takes the space from the content box, so the page padding is 28 pt plus the 36 pt footer for the same 64 pt bottom margin). Keep-with-next for headings is left out for all libraries, because pdfmake's only mechanism for it (the `pageBreakBefore` hook) re-runs the layout. React-PDF's default English hyphenation is turned off (`Font.registerHyphenationCallback`), since the other libraries do not hyphenate.

S8 renders batches of distinct invoices (`src/lib/invoice-batch.ts`: the S2 layout with its own number, customer, quantities and prices per index, placeholder data only): the scaling curve with 1,000 invoices at 1, 2, 4, 8 and 16 workers, then 10,000 invoices with one worker per logical core. Every batch runs in a fresh process. React-PDF, pdfmake and the WebAssembly engine run in a `worker_threads` pool with one engine per worker that takes indices from a shared counter. The native engine keeps that many `render()` calls in flight on one engine, which renders off the event loop; moving it to `renderMany()` is a follow-up. Each worker sets up and renders one invoice before the clock starts. Every output gets a cheap PDF check, the first and last invoice of each batch pass the full gate. Reported: docs/s, speedup and efficiency over one worker, CPU time per document (user and system time of the whole process), `maxRSS` and the RSS before the batch. Building an invoice's data happens inside the measured loop in every library and costs far less than a render.

The S8 e-invoice batches measure what an embedded electronic invoice costs. The RentnerPDF engines (`rentnerpdf` and `rentnerpdf-wasm`, the libraries with `eInvoice` in `src/adapters/index.ts`) render the 1,000-invoice batch again at one and four workers with `eInvoice` on `Document` (`--quick`: 24 invoices at one worker, so the quick CI run covers the native path). `src/lib/e-invoice.ts` maps each batch invoice to the input of `createInvoice()`: the printed parties, lines, prices and 19 % VAT, a placeholder VAT ID per party, the footer's IBAN and BIC and 14 days to pay. The engine writes the Factur-X XML (profile EN 16931), checks it with the validation of the measured build (from v1.3.2 on the full EN 16931 rules of `validateXmlInvoice()`, before only the basic rules of the input) and embeds it in a PDF/A-3b file dated with the invoice date. Building the invoice model happens inside the measured loop. The report shows these batches in their own table: docs/s, CPU per document, docs/s relative to the plain batch of the same size and parallelism, and the extra CPU per invoice over it, all from the same run. Besides the full gate, the first and last e-invoice of each batch need a `factur-x.xml` attachment with the invoice number, and the attached XML must pass `validateXmlInvoice()` of the measured build without errors; a build without that function skips this check. In Node.js and Bun the validation runs in the native addon, also with the WebAssembly engine, as in an installation with the platform package. The other libraries render plain batches only, and the README's S8 focus area stays the plain 10,000-invoice batch.

S9 keeps N = 1, 4, 16 and 64 renders of the S2 invoice in flight in one process (at least 400 renders per level after 20 sequential warm-up renders) and reports docs/s, p50/p99/max latency from call to result and peak RSS. No library gets a worker pool here; S8 measures pools.

S10 is no scenario of its own: the report compares `rentnerpdf` and `rentnerpdf-wasm` for every scenario both ran (warm median, peak RSS, docs/s, latency and drift of the load scenarios) and adds the WebAssembly instance's linear memory after the last render, which never shrinks.

S11 is the S3 report at 50 times the length: 1,250 chapters on 5,000 pages, generated on first use so other scenarios never pay for it. Its text-fidelity check searches the strings in document order. A library that crashes or runs out of memory is reported as an error with its message (stability); on Linux the harness stops any child at three quarters of the machine's memory, so one library cannot take the runner and every other result with it. Each library and runtime gets 30 minutes (`timeLimitMs`); a longer run is stopped and reported as "did not finish within 30 min", so the weekly report ends. The adapter tests skip S11 because S3 covers the same adapter code. The full benchmark report runs S11. The quick CI run covers S2, S8, S9 and S13.

S13 starts a server process (`node:http` on Node.js, `Bun.serve` on Bun) with `/invoice` (renders S2) and `/health`. The orchestrator, a separate Bun process, keeps 8 `/invoice` requests in flight for 10 s after a 2 s warm-up while a probe calls `/health` every 10 ms. The server measures its event loop over exactly that window: a timer-drift probe (a chain of 1 ms timers, lateness per tick) in every runtime and `monitorEventLoopDelay` on Node.js (Bun implements it, but its numbers are not verified against Node's). Reported: drift and loop-delay p50/p99/max, `/health` and `/invoice` latency, PDFs/s and peak RSS. The React path (`rentnerpdf-react`) also runs S13.

S14 compares RentnerPDF's authoring paths on S2, S4 and S12: `rentnerpdf` (the own JSX runtime, as above), `rentnerpdf-factories` (the factories `document()`, `page()`, `view()`, … build the IR directly) and `rentnerpdf-react` (the components of `@rentnerkev/pdf/react` from React's automatic runtime, rendered with `renderToPdf`: `react-dom/static`, then the engine's markup parser; React's production build, as on a server). All three build the same trees from `src/adapters/rentnerpdf-documents.ts`, written against `h(component, props)`, which is what JSX compiles to, and render byte-identical PDFs. The report's S14 table shows each path's warm median and its overhead over the factories, and the JS heap of one render: after a full GC, `heapUsed` is sampled every millisecond during one extra render (Node's V8 heap; Bun's JSC numbers are not comparable). The React adapter loads the `react` that `dist/react.js` resolves (the repository's dev dependency), so no React version enters the harness for it.

## Run

```sh
bun run bench:install          # once, from the repository root
bun run build                  # release build of RentnerPDF for its adapter
bun run bench                  # all scenarios, libraries and runtimes on the PATH
bun run bench --quick --library rentnerpdf --scenario s1
bun run bench --library rentnerpdf,rentnerpdf-factories,rentnerpdf-react --scenario s2,s4,s12   # S14
bun run bench --scenario s2 --library pdfmake --runtime node
bun run bench --quick          # smoke test; numbers are not comparable
bun run bench --scenario s8,s9,s13 --library pdfmake,rentnerpdf,rentnerpdf-wasm
bun run bench --scenario s11 --library rentnerpdf,rentnerpdf-wasm --quick
bun run bench:report           # re-render results/report.md from results/latest.json
bun run build:wasm             # the WebAssembly engine for rentnerpdf-wasm (S10)
bun run bench:budgets          # performance budgets (D-13) of this platform
bun run bench:budgets --tier pull-request   # only the budgets pull requests check
bun run bench:publish <candidate-directories>... --published-baseline <previous-results.json> --readme README.md
```

Benchmark runs resolve `--out` and other relative paths from `benchmarks/`. `bench:publish` resolves paths from the repository root.

Results land in `benchmarks/results/` (git-ignored): a JSON file per run, `latest.json`, `report.md` and the PDFs that passed through the correctness gate in `out/`. A run with `--out`, such as each budget run, writes only its own file and leaves `latest.json` and `report.md` unchanged.

## Method

- Every library, scenario and runtime runs in its own process (`src/measure/child.ts`), loading only that library; the load scenarios start one process per S8 batch (`mass.ts`), S9 level (`concurrency.ts`) and S13 server (`server.ts`).
- **Warm:** every mitata sample in a warm process, none trimmed as outliers, with forced GC between samples (`Bun.gc`, Node with `--expose-gc`). **Docs/s:** sequential batch of 200 documents. **Cold start:** wall time of a fresh process that loads, sets up and renders once (10 runs after one discarded run).
- **Memory:** `process.resourceUsage().maxRSS` and sampled `process.memoryUsage()` peaks of the warm process. Bun's `maxRSS` equivalence is not verified yet.
- **Same inputs:** all libraries embed the same Roboto TTF files (shipped inside pdfmake) and the same generated PNG logo; invoice strings are formatted once and shared.
- **Correctness gate** (`src/lib/gate.ts`): PDF header, page count, key strings in the extracted text (pdf.js via unpdf), embedded font programs without standard-14 fonts, and `qpdf --check` when qpdf is on the PATH. Text fidelity (every printed string extractable) is reported but does not fail the gate.

## Viewer and live preview

```sh
bun install --cwd benchmarks/viewer --frozen-lockfile --ignore-scripts
RENTNERPDF_BASELINE=../RentnerPDF-release bun run --cwd benchmarks/viewer measure
```

`viewer/` measures Chromium from outside the page, with the timestamps of its compositor frames: the first visible page of every PDF viewer, and the time from an edit to the updated page in `<PdfPreview>` for a two-page invoice and a 100-page report. Three of the PDFs are written by RentnerPDF and one by pdfmake.

Each viewer is bundled with code splitting, as the bundler of an app does it. Its page names the scripts that it imports statically as `modulepreload`, as Vite does. Each sample opens a PDF in a new browser context (`first-page.ts`):

- `local`: from a local server without delay.
- `network`: over a simulated connection with 50 ms per request and 10 Mbit/s shared by all of them.
- `preload`: the same connection, and the page also has a preload hint for the engine of RentnerPDF or the worker of PDF.js.
- `cached`: the same connection, for the second visit in a browser context. The browser has the code but not the PDF.

The server compresses scripts and WebAssembly with Brotli and answers range requests with an `ETag`, for every viewer alike.

`drawing.ts` measures how long RentnerPDF and PDF.js take to draw a page, through the API of each package. It draws 45 pages in a row, each on a canvas of its own, at 100% and 200%, and counts the last 40. PDF.js draws with its print intent, because it otherwise waits for frames of the display, and RentnerPDF without its cache of drawn pages, because PDF.js has none.

The preview runs with a server route over the same connection and with the engine in a Web Worker. `RENTNERPDF_BASELINE` is a built checkout of an earlier release (relative to the repository root) that runs in turns with the current one, in the viewer (`baseline` in the samples) and in the preview; without it, only the current version is measured. `results/viewer/viewer.json` holds every sample and the p50 and p95 of the edits. `--quick` measures one round.

## Performance budgets

`benchmarks/budgets.json` lists the budgets: binary sizes (native, WebAssembly, gzipped WebAssembly), peak RSS and the V8 heap of one render for S2 and S12, the S8 batch with e-invoices over the same batch without, an absolute bound on the S13 event-loop p99 for RentnerPDF, the S14 React-path overhead and RentnerPDF's time over pdfmake's for S2 and S4 (a ratio, so the runner's speed cancels out; each platform checks the ratios whose variance allows it). Each budget has a baseline with a tolerance or an absolute `max` per platform (Linux, Windows), a `tier` and the variance measurements behind it. A budget with empty `platforms` still needs its first limit: runs measure and report it without a verdict, and fail if they get no value. `bun run bench:budgets` runs the harness for the budgets of this platform three times (`--repeats`), compares the medians (the minimum for heap peaks) and exits with code 1 on a regression; it writes every value to `results/budgets/measurements.json`. The `Performance` workflow runs the `pull-request` tier (binary sizes, S2 peak RSS and render heap) on every pull request and main push on Linux, and every budget weekly and on demand on Linux and Windows (`--tier` selects them). The maintainer approval procedure is in the [automation guide](../.github/AUTOMATION.md#checks-and-protected-main). `bun run bench:budgets --from <measurements.json> --update` writes measured medians as new baselines. For a budget without a limit it prints the entry to add by hand, since the tolerance is a decision.

## Published report

The `Benchmark report` workflow compares the unreleased RentnerPDF candidate with the immediate published stable release on four-vCPU GitHub-hosted Linux runners. Each scenario group builds both revisions and measures them with the candidate's harness on one runner, so both releases use the same CPU. The order alternates between scenarios. pdfmake and React-PDF run their focus scenario on the same runner. When the baseline release published its README figures from another run, the README table projects every figure onto that run with the ratio between the published and the re-measured value, so the baseline keeps its published figures. `references/v<version>-readme.json` holds them for v1.2.1 and later, and the report lists the factors. Add the file of a release, with the unrounded figures of its README, before publishing the report of its successor. Both revisions also render the S8 e-invoice batches with the candidate's harness, so the report's S8 e-invoice table shows on one runner how much each release's validation and embedding add per invoice. The README shows the first page of three PDFs in each viewer over localhost, and the report has every viewer measurement. The viewer rows are projected in the same way when `references/v<version>-viewer.json` holds the medians and p90s that the baseline release published: RentnerPDF gets its change against the baseline, measured in turns on one runner, and the other viewers keep their published figures while the browser and their versions are the same. Add that file together with the README reference.

Two measures keep a busy runner from looking like a faster release:

- **Warm-up:** the agent of a GitHub-hosted runner takes up to one of the four cores for about five seconds after Bun first uses all of them, and again after Node.js does. A native S8 batch or S13 server measured in that time is 8 to 18% slower at the same CPU time per PDF. Waiting before the measurement does not help, because the agent reacts to the load. Each job therefore first runs the S13 server twice on both runtimes and discards the results.
- **Rounds:** `bun run pairs` repeats the native S8 batch of 10,000 invoices and the native S13 server in eight rounds on Node.js and Bun. Each round measures both releases back to back, and the release that runs first changes with every round. `baseline.json` and `candidate.json` keep every round in `rounds`, and the figures of the record become the medians of the rounds. The README multiplies the baseline's median by the median of the eight ratios. The report shows the change and the spread, which is the lowest and the highest round. A spread that includes 0% shows no clear difference. Results without `rounds`, such as those of v1.3.2 and earlier, are read as before.

The report also warns when the CPU cores in use (CPU time per second) of the two releases differ by more than 5% in the long S8 batch or in S13, but the CPU time per PDF does not. Then the runner can be the reason for the change.

The workflow uploads `README.md`, `docs/benchmarks.md`, `docs/benchmark-results.json` and the viewer samples as `benchmark-report`. To regenerate the report, pass the downloaded directories containing `baseline.json`, `candidate.json` and `comparison.json` to `bun run bench:publish`. Reports from v1.2.1 and earlier compared separate runs: pass the candidate directories with `--published-baseline` and the previous tag's raw results to reproduce them. The full harness supports competitor adapters for development and performance budgets.
