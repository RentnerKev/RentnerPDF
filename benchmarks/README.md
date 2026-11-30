# RentnerPDF benchmarks

Benchmark harness from [06 – Performance](../docs/planning/06-performance.md). It has its own `package.json` so competitor libraries never enter the product's dependency graph.

| Scenario | Content                                                     |
| -------- | ----------------------------------------------------------- |
| S1       | Hello world, one page                                       |
| S2       | One-page invoice: logo, address block, 20-row table, footer |

Libraries: React-PDF and pdfmake (versions pinned in `package.json`). RentnerPDF joins as an adapter once the engine renders documents (Phase 1).

## Run

```sh
bun run bench:install          # once, from the repository root
bun run bench                  # all scenarios, libraries and runtimes on the PATH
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
