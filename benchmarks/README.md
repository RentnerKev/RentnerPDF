# RentnerPDF benchmarks

Benchmark harness from [06 – Performance](../docs/planning/06-performance.md). It has its own `package.json` so competitor libraries never enter the product's dependency graph.

| Scenario | Content                                                                        |
| -------- | ------------------------------------------------------------------------------ |
| S1       | Hello world, one page                                                          |
| S2       | One-page invoice: logo, address block, 20-row table, footer with "Page x of y" |
| S3       | 100-page text report: 25 chapters with headed sections                         |
| S4       | Multi-page table: 10,000 rows, repeated header, zebra rows                     |
| S5       | Image catalog: 50 JPEG photos and 20 PNGs with alpha                           |
| S12      | 500-page statement: 24,000 rows with running totals                            |
| S14      | Authoring paths: S2, S4 and S12 via factories, JSX and React                   |

Libraries: React-PDF and pdfmake (versions pinned in `package.json`) and RentnerPDF itself. RentnerPDF is not published yet, so its adapter loads the package built in this repository (`dist/` and the native binary from `bun run build`); its install size is that build. Like the React-PDF adapter with `createElement`, it uses the documented component API through `jsx()` from `@rentnerkev/pdf/jsx-runtime`, because the harness runs `.ts` files without a JSX transform. Scenarios it cannot render are reported as "not supported" instead of failing; since Phase 2 round 2 it renders S1–S5 and S12.

S2 prints the same pre-formatted strings in every library: RentnerPDF builds the item table with `Table`, `Row` and `Cell` (relative `fr` column widths, `even:` zebra rows) and uses the font's own line height (`leading-[normal]`) like React-PDF and pdfmake. The footer shows the bank line and "Page 1 of 1" in every library: React-PDF with a fixed `render` text, pdfmake with its `footer` function, RentnerPDF with the `PageNumber`/`TotalPages` placeholders in an absolutely positioned footer.

S5 draws 70 images at 150 × 112.5 pt with a caption, three per row and twelve per A4 page (six pages): 50 landscape photos (baseline JPEG, 320 × 240) and 20 badges with soft alpha edges (RGBA PNG, 240 × 180). The harness draws them procedurally with a fixed seed and encodes them itself (`src/lib/jpeg.ts`, `src/lib/png.ts`), so no binary fixtures are needed; `bun run bench` writes them once to `results/inputs/` before any process is measured, and every library reads the same files. Each adapter passes them the idiomatic way (pdfmake: data URLs in `images`, React-PDF: `{ data, format }`, RentnerPDF: `<Image src={bytes}>`). The correctness gate also counts the image XObjects. RentnerPDF's warm renders reuse the decoded PNGs from its engine-scoped image cache (on by default); its first render shows the cost without the cache.

S4 is a ledger of 10,000 generated bookings (`src/lib/ledger.ts`, fixed seed) in five columns (date, voucher, text, account, amount) in Roboto 8 pt. Every library uses its idiomatic table: RentnerPDF a data-driven `<Table data columns>` whose amounts are integer cents written by the column's number format, pdfmake a `table` with `headerRows: 1` and the layout's `fillColor` for zebra rows, React-PDF rows of `View`s with a `fixed` header row (it has no table component). Rows are 14 pt high in every library (an explicit row height), and a page holds the header and exactly 50 rows with room to spare, so all libraries end at 200 pages even where their text metrics differ slightly. The other libraries print the same amount strings, formatted before rendering. S12-style: 24,000 rows on 500 pages with carried-forward and brought-forward rows ("Übertrag") at every page break; only RentnerPDF has running totals, so pdfmake and React-PDF are reported as not supported. Both scenarios take fewer warm samples (S4: 5, S12: 3), a throughput batch of 5 and 3 documents and at most 3 cold starts, and a child process may run for an hour, so the slowest library finishes (React-PDF needs two to four minutes per S4 render on the development machine); `--quick` renders them once per library, without warm samples, batch or cold starts.

S3 is generated placeholder text (`src/lib/text-report.ts`, fixed seed) in Roboto 10 pt on 14 pt lines. Each chapter starts on a new page and fills about three and a half pages, so every library ends at exactly 100 pages even where its line breaks differ slightly. Every page shows "Page x of y" right-aligned in the bottom margin, its text 805 pt from the top in every library: React-PDF with a fixed `render` text, pdfmake with its `footer` function, RentnerPDF with `Page footer` and the `PageNumber`/`TotalPages` placeholders (its footer takes the space from the content box, so the page padding is 28 pt plus the 36 pt footer for the same 64 pt bottom margin). Keep-with-next for headings is left out for all libraries, because pdfmake's only mechanism for it (the `pageBreakBefore` hook) re-runs the layout and made S3 about six times slower on the development machine. React-PDF's default English hyphenation is turned off (`Font.registerHyphenationCallback`), since the other libraries do not hyphenate.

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
bun run bench:report           # re-render results/report.md from results/latest.json
```

Results land in `benchmarks/results/` (git-ignored): a JSON file per run, `latest.json`, `report.md` and the PDFs that passed through the correctness gate in `out/`.

## Method

- Every library, scenario and runtime runs in its own process (`src/measure/child.ts`), loading only that library.
- **Warm:** mitata samples in a warm process, with forced GC between samples (`Bun.gc`, Node with `--expose-gc`). **Docs/s:** sequential batch of 200 documents. **Cold start:** wall time of a fresh process that loads, sets up and renders once (10 runs after one discarded run).
- **Memory:** `process.resourceUsage().maxRSS` and sampled `process.memoryUsage()` peaks of the warm process. Bun's `maxRSS` equivalence is not verified yet.
- **Same inputs:** all libraries embed the same Roboto TTF files (shipped inside pdfmake) and the same generated PNG logo; invoice strings are formatted once and shared.
- **Correctness gate** (`src/lib/gate.ts`): PDF header, page count, key strings in the extracted text (pdf.js via unpdf), embedded font programs without standard-14 fonts, and `qpdf --check` when qpdf is on the PATH. Text fidelity (every printed string extractable) is reported but does not fail the gate.

Local numbers are for development only. Publishable numbers come from the dedicated benchmark machine (D-12).
