# Spike E – React integration

Decisions: **D-09 – React integration** and **D-07 – API layers** ([05 – API](../05-api.md#d-09--react-integration)). Date: 30.11.2026. Status: **Accepted** at the decision gate.

> [!NOTE]
> The spike code was deleted at the Phase 0 decision gate. Code links point to commit [`0ce7af5`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52), where the reproduce steps below still work.

## Question

Is the recommended combination viable and fast enough?

- **A. Own JSX runtime** with lazy elements, async components and a lightweight `createContext`/`useContext`.
- **D. Full React through `react-dom/static`** (`prerender` with Web Streams, `prerenderToNodeStream`): React renders the RentnerPDF components to a restricted custom-element markup, Rust parses it into the IR.
- **B. Element walker** (Satori-style) as a comparison; **C. `react-reconciler`** only as a reference.

## Setup

| Item       | Value                                                                                                                                                                                                                                                                                                         |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| TypeScript | [`web/spikes/react-integration`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/web/spikes/react-integration) with its own `package.json`, `bun.lock`, `bunfig.toml` and `tsconfig.json`                                                                              |
| Rust       | [`core/spikes/react-integration`](https://github.com/RentnerKev/RentnerPDF/tree/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/react-integration): standalone Cargo workspace (`rpdf-spike-markup` library, `rpdf-spike-napi` Node-API cdylib), target directory `core/target/spikes/react-integration` |
| React      | 19.3.1 (latest 19.x) and 19.0.0 (npm aliases `react-19-0`/`react-dom-19-0`, redirected at bundle time because react-dom refuses a mismatched `react`)                                                                                                                                                         |
| Runtimes   | Node.js 25.8.2 (bundles built with `Bun.build`, Node cannot run TSX) and Bun 1.4.5 (TS sources and the same bundles)                                                                                                                                                                                          |
| Toolchain  | TypeScript 7.0.2, Rust 1.99.1 (`core/rust-toolchain.toml`), napi 3.16.3, release profile with LTO and `codegen-units = 1`                                                                                                                                                                                     |
| Machine    | Windows 11 Pro (10.0.26300), 12th Gen Intel Core i7-1255U (10 cores / 12 threads), 24 GB RAM; a shared development laptop (see [measurement caveats](#measurement-caveats))                                                                                                                                   |

Reproduce (from `web/spikes/react-integration`):

```bash
bun install
bun run verify   # cargo fmt/clippy/test, release addon, tsc, oxlint, bun test, check matrix
bun run bench    # all measurements, Markdown tables on stdout, raw JSON in dist/bench.json
bun run clean    # removes dist/ and core/target/spikes/react-integration
```

## What was built

| Part            | Content                                                                                                                                                                                                                                                                                                             |
| --------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Shared model    | Prop types for `Document`, `Page`, `View`, `Text`, `Span`, `Image`, `Table`, `Row`, `Cell`, `PageNumber`, `TotalPages`, generic over the runtime's node type (`PdfNode` or `ReactNode`). A type-level test asserts that all non-node props are identical in both paths                                              |
| A – own runtime | `jsx`/`jsxs`/`jsxDEV`, lazy elements, async components, promise children, `createContext`/`useContext` (provider chain captured per element), React-like component stacks in errors, host components marked with a symbol                                                                                           |
| B – walker      | Walks React elements, calls function components directly, unwraps `memo`/`forwardRef`; shares the IR builder with A                                                                                                                                                                                                 |
| D – React       | Components that render `rpdf-*` custom elements with `createElement` (no global JSX augmentation); `renderToMarkup()` with stream auto-detection, `onError` → rejection, `timeoutMs`; a per-render registry (context) for image bytes and table data                                                                |
| Rust            | Zero-copy tokenizer and parser for the markup dialect, JSON decoder for A/B, one prototype IR, one normalization/validation pass (anonymous text boxes, table structure, indices) shared by both inputs, Node-API binding loaded with `process.dlopen` in Node and Bun                                              |
| Scenarios       | S2-like invoice (logo, two address blocks, 20-row element table, footer with page placeholders) and S4-like ledger with 10,000 rows, element-based (`Row`/`Cell`) and data-driven (`Table data/columns`). Own-runtime and React versions share one body; a test asserts that they differ only in pragma and imports |

The markup dialect is documented in [`markup.rs`](https://github.com/RentnerKev/RentnerPDF/blob/0ce7af500f0fd8b22a126f305cb916d5ff47ed52/core/spikes/react-integration/crates/rpdf-spike-markup/src/markup.rs). Example (React 19.3.1 output, shortened):

```html
<rpdf-document title="Invoice 2026-0815" lang="de-DE" author="Example Supplier GmbH"><rpdf-page size="A4" class="px-[20mm] py-[15mm] text-[10pt]"><rpdf-slot name="footer"><rpdf-text class="text-xs text-right text-gray-500">Page <rpdf-page-number></rpdf-page-number> of <rpdf-total-pages></rpdf-total-pages></rpdf-text></rpdf-slot><rpdf-view class="flex flex-row items-start justify-between mb-8"><rpdf-image asset="0" alt="Example Supplier GmbH logo" class="w-[40mm]"></rpdf-image>…<rpdf-text class="text-sm">No. <!-- -->2026-0815</rpdf-text>…<rpdf-table columns="[{&quot;key&quot;:&quot;position&quot;,…}]" repeat-header="" class="text-sm odd:bg-gray-50">…</rpdf-table></rpdf-page></rpdf-document>
```

## Results

### Behavior

`bun run checks` runs 21 checks (`src/checks`) in six configurations; `bun test` runs them again under Bun with React's development build. Production builds are bundled with `NODE_ENV=production`.

| Check                                                                                                                | Bun, TS, 19.3.1 dev | Node, 19.3.1 | Bun, 19.3.1 | Node, 19.0.0 | Bun, 19.0.0 | Node, 19.3.1 dev |
| -------------------------------------------------------------------------------------------------------------------- | ------------------- | ------------ | ----------- | ------------ | ----------- | ---------------- |
| D: `useContext` and `use(Context)`, nested providers, `<Ctx>` and `<Ctx.Provider>`                                   | pass                | pass         | pass        | pass         | pass        | pass             |
| D: `useMemo`, `useState`, `useRef`, `useId` (unique ids); `useEffect`/`useLayoutEffect` never run, no console errors | pass                | pass         | pass        | pass         | pass        | pass             |
| D: `use()` inside `<Suspense>` waits for async data, no fallback in the output                                       | pass                | pass         | pass        | pass         | pass        | pass             |
| D: `use()` without a boundary (shell suspends) waits as well                                                         | pass                | pass         | pass        | pass         | pass        | pass             |
| D: error outside `<Suspense>` rejects with the original error and a component stack                                  | pass                | pass         | pass        | pass         | pass        | pass             |
| D: error inside `<Suspense>` rejects instead of rendering the fallback                                               | pass                | pass         | pass        | pass         | pass        | pass             |
| D: rejected `use()` promise rejects the render                                                                       | pass                | pass         | pass        | pass         | pass        | pass             |
| D: `timeoutMs` aborts a never-settling render (≈ 50–70 ms)                                                           | pass                | pass         | pass        | pass         | pass        | pass             |
| D: Rust rejects the markup of an aborted render (`INCOMPLETE_RENDER`)                                                | pass                | pass         | pass        | pass         | pass        | pass             |
| D: registry deduplicates assets; 1,000 data rows stay out of the markup (1.0 KiB markup, 64 KiB side channel)        | pass                | pass         | pass        | pass         | pass        | pass             |
| D: React drops object/array/function props on custom elements                                                        | pass                | pass         | pass        | pass         | pass        | pass             |
| D: `async` function components (information only)                                                                    | renders             | renders      | renders     | renders      | renders     | renders          |
| A: lazy elements (components run inside `render()`)                                                                  | pass                | pass         | pass        | pass         | pass        | pass             |
| A: async components and promise children keep document order                                                         | pass                | pass         | pass        | pass         | pass        | pass             |
| A: `createContext`/`useContext`, nested providers, read before `await`                                               | pass                | pass         | pass        | pass         | pass        | pass             |
| A: `useContext` after `await` fails with a clear message                                                             | pass                | pass         | pass        | pass         | pass        | pass             |
| A: errors carry a component stack (sync including parents, async)                                                    | pass                | pass         | pass        | pass         | pass        | pass             |
| A = B = D: S2 invoice, byte-identical canonical IR                                                                   | pass                | pass         | pass        | pass         | pass        | pass             |
| A = B = D: S4 element table (200 rows), byte-identical canonical IR                                                  | pass                | pass         | pass        | pass         | pass        | pass             |
| A = B = D: S4 data table (200 rows), byte-identical canonical IR                                                     | pass                | pass         | pass        | pass         | pass        | pass             |
| B: a hook call fails outside React                                                                                   | pass                | pass         | pass        | pass         | pass        | pass             |

"Byte-identical" means Rust's canonical JSON of the normalized IR is the same string for the own runtime, the walker, `prerender` and `prerenderToNodeStream` (React 19.0.0 has no `prerender` in its Node build, so it compares three paths).

### React markup details

| Aspect                           | Observed (React 19.0.0 and 19.3.1 unless noted)                                                                                                                                                                                                                      | Handling                                                                                                                                                                     |
| -------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `className`                      | Rendered as `class` on custom elements                                                                                                                                                                                                                               | Parser reads `class` into `cls`                                                                                                                                              |
| `style` object                   | Serialized with React DOM rules: camelCase → kebab-case, `ms` prefix → `-ms-`, numbers get `px` unless unitless or `0`, values trimmed, `null`/booleans/`''` dropped                                                                                                 | Parser reads the CSS text; the JSON decoder applies the same rules (React's `unitlessNumbers` list) to style objects, so both inputs produce the same declarations           |
| Booleans                         | `true` → `name=""`, `false` omitted                                                                                                                                                                                                                                  | Components pass `''`/`undefined` explicitly (version-independent)                                                                                                            |
| Objects, arrays, functions       | Omitted on custom elements                                                                                                                                                                                                                                           | Components serialize explicitly: `columns` as JSON attribute, element props (`header`/`footer`) as `<rpdf-slot>`, bytes and table data via the registry                      |
| Escaping                         | Text and attributes escape `& < > " '` as `&amp; &lt; &gt; &quot; &#x27;`                                                                                                                                                                                            | Decoder accepts these, numeric references, `&apos;` and `&nbsp;`; anything else is rejected                                                                                  |
| Adjacent text                    | Separated by `<!-- -->` (`No. <!-- -->2026-0815`)                                                                                                                                                                                                                    | Comments are ignored and adjacent text merges                                                                                                                                |
| Whitespace                       | No whitespace is added; JSX whitespace rules apply before React                                                                                                                                                                                                      | Whitespace-only runs in block containers are dropped, text whitespace is kept                                                                                                |
| Completed Suspense boundary      | `<!--$-->…<!--/$-->`                                                                                                                                                                                                                                                 | Ignored                                                                                                                                                                      |
| Error inside a boundary          | `<!--$!--><template></template>fallback<!--/$-->`, `onError` called, `prerender` resolves                                                                                                                                                                            | `renderToMarkup` rejects on any `onError`; Rust rejects `$!` as `INCOMPLETE_RENDER`                                                                                          |
| Aborted render, pending boundary | 19.0.0: `<!--$!-->…` (as above). 19.3.1 (both APIs): `<!--$?--><template id="B:0"></template>fallback<!--/$-->` **plus a trailing `<script>`**                                                                                                                       | Rust rejects `$?` and any non-`rpdf-` element (`template`, `script`)                                                                                                         |
| Aborted render, pending shell    | 19.0.0: the promise rejects. 19.3.1 (both APIs): resolves with an **empty** prelude (plus `onError`)                                                                                                                                                                 | Wrapper rejects on `onError`; Rust rejects markup without `<rpdf-document>`                                                                                                  |
| `useId`                          | 19.0.0 `:R7:`, 19.3.1 `_R_7_`                                                                                                                                                                                                                                        | Opaque string, passes through as `id`                                                                                                                                        |
| API surface                      | `react-dom/static` (Node build) has `prerender` only since **19.2.0**; 19.0/19.1 offer only `prerenderToNodeStream` there (`prerender` lives in `static.edge`/`static.browser`). Bun resolves the Node build; workerd/edge resolve the edge build (`prerender` only) | `renderToMarkup` feature-detects (`prerender` if present, else `prerenderToNodeStream`) through a namespace import; named imports of missing exports would fail at link time |
| Timeouts                         | `AbortSignal.timeout()` uses an unref'd timer in Node: a never-settling `use()` promise lets Node exit with "unsettled top-level await" (exit code 13) instead of failing                                                                                            | `timeoutMs` uses a ref'd `setTimeout` + `AbortController`                                                                                                                    |

### Performance

`bun run bench`: every (runtime, React build, path, scenario) runs in its own process; 3 rounds; S2 with 200 warm-up and 500 measured renders, S4 elements 5 + 25, S4 data 20 + 60. Each process also performs one render with heap sampling (checkpoints between phases plus a 1 ms timer) after a full GC.

- **Total:** median over the three rounds of each round's median, end to end from the root element to the Rust IR. **Best:** fastest round median.
- **Render:** own runtime / walker building the IR object, or React's `prerender` including stream collection. **Encode:** `JSON.stringify` of the IR (A, B) or of the side channel (D). **Rust:** the Node-API call including the boundary crossing, decode, normalization and dropping the IR.
- **React share:** Render / Total for D. **Heap:** sampled peak `heapUsed` above the post-GC baseline (Node only; Bun's JSC numbers are not comparable and round to 0 for small documents). **Transfer:** bytes handed to Rust (D: markup + side channel).

**S2 invoice** (261 IR nodes):

| Runtime     | Path                               | Total ms | Best ms | Render ms | Encode ms | Rust ms | React share | Heap MB | Transfer KiB |
| ----------- | ---------------------------------- | -------- | ------- | --------- | --------- | ------- | ----------- | ------- | ------------ |
| Node 25.8.2 | A own runtime                      | 0.15     | 0.14    | 0.03      | 0.03      | 0.08    | –           | 0.1     | 7.1          |
| Node 25.8.2 | B walker                           | 0.18     | 0.16    | 0.06      | 0.03      | 0.08    | –           | 0.1     | 7.1          |
| Node 25.8.2 | D `prerender`                      | 0.42     | 0.39    | 0.31      | 0.00      | 0.10    | 74 %        | 0.3     | 8.1          |
| Node 25.8.2 | D `prerenderToNodeStream`          | 0.41     | 0.41    | 0.31      | 0.00      | 0.10    | 74 %        | 0.2     | 8.1          |
| Node 25.8.2 | D 19.0.0 (`prerenderToNodeStream`) | 0.42     | 0.38    | 0.31      | 0.00      | 0.11    | 75 %        | 0.2     | 8.1          |
| Node 25.8.2 | D 19.3.1 development build         | 2.01     | 1.76    | 1.78      | 0.00      | 0.17    | 88 %        | 0.5     | 8.1          |
| Bun 1.4.5   | A own runtime                      | 0.13     | 0.11    | 0.03      | 0.02      | 0.07    | –           | –       | 7.1          |
| Bun 1.4.5   | B walker                           | 0.11     | 0.11    | 0.03      | 0.02      | 0.06    | –           | –       | 7.1          |
| Bun 1.4.5   | D `prerender`                      | 0.34     | 0.25    | 0.25      | 0.00      | 0.10    | 71 %        | –       | 8.1          |
| Bun 1.4.5   | D `prerenderToNodeStream`          | 0.48     | 0.27    | 0.35      | 0.00      | 0.13    | 72 %        | –       | 8.1          |
| Bun 1.4.5   | D 19.0.0 (`prerenderToNodeStream`) | 0.32     | 0.26    | 0.23      | 0.00      | 0.08    | 71 %        | –       | 8.1          |

**S4, element-based** (10,000 `Row`s × 5 `Cell`s, 110,016 IR nodes):

| Runtime     | Path                               | Total ms | Best ms | Render ms | Encode ms | Rust ms | React share | Heap MB | Transfer KiB |
| ----------- | ---------------------------------- | -------- | ------- | --------- | --------- | ------- | ----------- | ------- | ------------ |
| Node 25.8.2 | A own runtime                      | 164.5    | 154.5   | 38.0      | 15.8      | 111.4   | –           | 44.6    | 2,189.5      |
| Node 25.8.2 | B walker                           | 200.8    | 151.3   | 55.2      | 18.9      | 124.4   | –           | 32.6    | 2,189.5      |
| Node 25.8.2 | D `prerender`                      | 227.5    | 209.6   | 125.4     | 0.01      | 99.1    | 55 %        | 60.3    | 2,268.1      |
| Node 25.8.2 | D `prerenderToNodeStream`          | 226.4    | 211.2   | 127.4     | 0.01      | 96.7    | 56 %        | 59.9    | 2,268.1      |
| Node 25.8.2 | D 19.0.0 (`prerenderToNodeStream`) | 208.7    | 194.0   | 124.4     | 0.01      | 99.0    | 60 %        | 60.0    | 2,268.1      |
| Node 25.8.2 | D 19.3.1 development build         | 1,237.0  | 1,234.0 | 1,140.2   | 0.01      | 96.7    | 92 %        | 61.4    | 2,268.1      |
| Bun 1.4.5   | A own runtime                      | 107.8    | 80.4    | 15.4      | 11.0      | 79.9    | –           | –       | 2,189.5      |
| Bun 1.4.5   | B walker                           | 76.2     | 74.5    | 10.9      | 6.8       | 57.3    | –           | –       | 2,189.5      |
| Bun 1.4.5   | D `prerender`                      | 139.8    | 96.4    | 68.7      | 0.02      | 67.4    | 49 %        | –       | 2,268.1      |
| Bun 1.4.5   | D `prerenderToNodeStream`          | 155.1    | 105.4   | 74.7      | 0.01      | 78.3    | 48 %        | –       | 2,268.1      |
| Bun 1.4.5   | D 19.0.0 (`prerenderToNodeStream`) | 178.3    | 148.0   | 89.3      | 0.01      | 83.9    | 50 %        | –       | 2,268.1      |

**S4, data-driven** (`<Table data={rows} columns={…} />`, 10,000 rows, 5 IR nodes plus one data set):

| Runtime     | Path                               | Total ms | Best ms | Render ms | Encode ms | Rust ms | React share | Heap MB | Transfer KiB |
| ----------- | ---------------------------------- | -------- | ------- | --------- | --------- | ------- | ----------- | ------- | ------------ |
| Node 25.8.2 | A own runtime                      | 25.0     | 16.9    | 1.77      | 5.42      | 16.8    | –           | 2.2     | 637.6        |
| Node 25.8.2 | B walker                           | 14.1     | 12.6    | 1.30      | 3.21      | 9.82    | –           | 2.2     | 637.6        |
| Node 25.8.2 | D `prerender`                      | 12.0     | 10.2    | 2.12      | 2.22      | 8.11    | 18 %        | 1.6     | 1.3 + 636.8  |
| Node 25.8.2 | D `prerenderToNodeStream`          | 8.96     | 8.93    | 1.30      | 1.49      | 5.88    | 14 %        | 1.6     | 1.3 + 636.8  |
| Node 25.8.2 | D 19.0.0 (`prerenderToNodeStream`) | 11.9     | 11.4    | 1.91      | 1.87      | 8.16    | 16 %        | 1.6     | 1.3 + 636.8  |
| Node 25.8.2 | D 19.3.1 development build         | 9.64     | 8.51    | 1.76      | 1.52      | 5.64    | 18 %        | 1.6     | 1.3 + 636.8  |
| Bun 1.4.5   | A own runtime                      | 5.94     | 4.66    | 0.48      | 1.13      | 3.56    | –           | –       | 637.6        |
| Bun 1.4.5   | B walker                           | 5.78     | 5.73    | 0.57      | 1.31      | 3.61    | –           | –       | 637.6        |
| Bun 1.4.5   | D `prerender`                      | 6.38     | 5.61    | 1.13      | 1.07      | 3.74    | 18 %        | –       | 1.3 + 636.8  |
| Bun 1.4.5   | D `prerenderToNodeStream`          | 4.53     | 4.39    | 0.85      | 0.81      | 2.69    | 19 %        | –       | 1.3 + 636.8  |
| Bun 1.4.5   | D 19.0.0 (`prerenderToNodeStream`) | 4.62     | 4.29    | 0.88      | 0.80      | 2.72    | 19 %        | –       | 1.3 + 636.8  |

Derived comparisons (medians of rounds):

| Comparison                                                                                | Node                                             | Bun                 |
| ----------------------------------------------------------------------------------------- | ------------------------------------------------ | ------------------- |
| S2: D (`prerender`) vs A                                                                  | 2.8× (+0.27 ms per invoice)                      | 2.6× (+0.21 ms)     |
| S4 elements: D vs A                                                                       | 1.4× (+63 ms)                                    | 1.3× (+32 ms)       |
| S4 data: D vs A                                                                           | equal within noise (best rounds 10.2 vs 16.9 ms) | 1.1× (+0.4 ms)      |
| S4 element table → data-driven table                                                      | A 6.6×, D 19× faster                             | A 18×, D 22× faster |
| Rust decode + normalization, S4 elements (inside Rust, from `rustMicros`): markup vs JSON | 67.0 vs 70.8 ms                                  | 51.2 vs 59.6 ms     |
| Development vs production React build (D)                                                 | S2 4.8×, S4 elements 5.4×                        | –                   |
| Markup vs JSON IR size                                                                    | S2 +14 %, S4 elements +3.6 %, data-driven equal  |                     |

### Rust decoder in isolation

`cargo run --release --example profile -- <file>` on the S4 element document (2.27 MB markup, 2.19 MB JSON, 110,016 nodes), best of 20:

| Input             | Allocator                                      | Parse ms | Normalize ms | Drop ms |
| ----------------- | ---------------------------------------------- | -------- | ------------ | ------- |
| Markup            | Windows system allocator                       | 30–33    | 14–16        | 19–22   |
| JSON (serde_json) | Windows system allocator                       | 27–33    | 11–14        | 14–22   |
| Markup            | mimalloc (temporary experiment, not committed) | 27       | 14           | 9       |
| JSON (serde_json) | mimalloc (temporary experiment, not committed) | 15       | 8            | 4       |

Ranges are separate runs on the loaded machine. The prototype allocates one `String` per class, text run and attribute and one `Vec` per node; the planned index arenas (D-11) and interned class strings (D-08) address exactly this cost. Inside the Node process the same work takes 1.4–1.9× as long as in isolation (cache and allocator pressure next to the JS heap).

### Measurement caveats

- The laptop was shared with two other spike sessions compiling Rust at the same time (up to seven `rustc` processes, ~45 % CPU load). A first single-round run measured D on Node for S4 elements at 456–640 ms; the three-round run measured 227 ms. Treat absolute numbers as indicative and rely on ratios between paths measured back to back; the Rust-internal time (identical code and input across paths) is the noise indicator.
- These are spike measurements, not benchmark results in the sense of [06](../06-performance.md#benchmark-system) (no dedicated machine, no confidence intervals, no PDF output).
- RSS peaks (in the raw data) include warm-up iterations and module loading (react-dom adds ~25 MB) and are not compared here.

### C – custom reconciler (reference, not built)

Option C was not prototyped because D met every behavior requirement. The coupling is visible in the published peer ranges (npm, 30.11.2026): each `react-reconciler` minor targets exactly one React minor.

| `react-reconciler` | Peer dependency |
| ------------------ | --------------- |
| 0.31.0             | `react@^19.0.0` |
| 0.32.0             | `react@^19.1.0` |
| 0.33.0             | `react@^19.2.0` |
| 0.34.0             | `react@^19.3.0` |

A library that ships a reconciler must either pin one React minor (forcing the app's React version) or maintain one host config per React minor, plus follow host-config API changes (the planning documents note the 19.2 `createContainer` change). D uses only `react-dom/static`, which the app already has, and ran unchanged on 19.0.0 and 19.3.1.

## Developer experience

What a React or TanStack Start developer writes. `renderToPdf` is the planned API; in the spike its first half is `renderToMarkup()` plus the Rust parser, and the S2 scenario under `src/scenarios/react` is complete working code:

```tsx
// Normal React file: the project's existing tsconfig ("jsx": "react-jsx"), no pragma.
import { use } from 'react'
import { Document, Page, Table, Text, renderToPdf } from '@rentnerkev/pdf/react'

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // Suspense data loading; renderToPdf waits
    return (
        <Document title={`Invoice ${data.number}`} lang="de-DE">
            <Page size="A4" className="px-[20mm] py-[15mm]" footer={<Footer />}>
                <Text role="h1" className="text-2xl font-bold">
                    Invoice
                </Text>
                <Table
                    data={data.items}
                    columns={invoiceColumns}
                    repeatHeader
                    className="text-sm odd:bg-gray-50"
                />
            </Page>
        </Document>
    )
}

// TanStack Start server function or server route
const pdf = await renderToPdf(<Invoice invoice={loadInvoice(id)} />, {
    engine,
    timeoutMs: 10_000,
})
return new Response(pdf, { headers: { 'content-type': 'application/pdf' } })
```

- **tsconfig:** nothing to change for React projects. The spike's settings match the TanstackDummy reference (`"jsx": "react-jsx"`, `"moduleResolution": "bundler"`, TypeScript 7.0.2, React 19.3.1). The components create `rpdf-*` elements through `createElement`, so the app's global `JSX.IntrinsicElements` stays untouched and nobody can write `<rpdf-view>` by accident.
- **Own runtime:** `/** @jsxImportSource @rentnerkev/pdf */` per file, or `jsxImportSource` in a dedicated tsconfig for a `pdf/` folder. The package must export `./jsx-runtime` and `./jsx-dev-runtime`; the runtime's `JSX` namespace needs `ElementType` (async components), `IntrinsicAttributes` (`key`) and an empty `IntrinsicElements`. Switching a file between the paths is an import change (verified by the scenario parity test and the type-level prop test).
- **Context and hooks:** app providers (theme, i18n, data clients) work when the PDF tree is rendered inside them; `use()`, `useContext`, `useMemo`, `useId` behave as in SSR. State setters and effects do nothing, which suits documents.

Pitfalls found:

1. **`NODE_ENV` matters.** React's development build is about 5× slower for element-heavy documents (S2 4.8×, S4 elements 5.4×). Servers must run with `NODE_ENV=production` or a bundle that inlines it; plain `node`/`bun` scripts load the development build by default, so each deployment recipe (D-23) should state and check it.
2. **Errors inside `<Suspense>` are silent in plain React SSR** (the fallback is rendered). `renderToPdf` must treat every `onError` as a failure, otherwise a PDF with "Loading…" ships.
3. **Hanging data:** without a ref'd timer a never-settling promise ends a Node process silently; `renderToPdf` needs `timeoutMs` (and `signal`).
4. **Mixing paths:** own-runtime components inside a React tree throw a clear message when React calls them. The reverse happens to work in the prototype because both component sets carry the same host marker; it should not be documented.
5. **`async` function components** render in `react-dom/static` 19.0 and 19.3 (information check), but React documents `async` components only for Server Components. The docs should recommend `use()` in the React path and `async` components in the own runtime.
6. **React-version spread:** `prerender` is missing from the Node build before 19.2, and abort output differs between 19.0 and 19.3; a namespace import plus feature detection and strict parsing covers both.
7. **Element walker (B)** gives cryptic errors for hooks (`Cannot read properties of null (reading 'useContext')`) and cannot do context or Suspense; it is not a DX option for React users.

## Findings

1. **D is viable.** React renders the components into a dialect that a ~600-line Rust tokenizer and parser turns into exactly the IR the own runtime produces (byte-identical canonical JSON for S2 and both S4 variants). Hooks, context, `use()` with and without Suspense, `useId`, error propagation and timeouts behave correctly on React 19.0.0 and 19.3.1, in Node.js and Bun, with production and development builds. Only public APIs are used (`react-dom/static`, `createElement`, `createContext`, `use`).
2. **One IR model holds.** JSON and markup decode into the same Rust types and run through one normalization and validation pass (anonymous text boxes, table structure, indices). The JS side does no validation in any path. Style objects follow React DOM semantics in both inputs (numbers are CSS pixels unless unitless), which matches D-08's "units like the browser".
3. **The markup parser is not a bottleneck.** Decoding the markup costs the same as decoding the equivalent JSON with serde_json (67 vs 71 ms in Node, 51 vs 60 ms in Bun for 110,000 nodes); markup is only 4–14 % larger than the JSON IR. Both decoders are dominated by allocation (system allocator vs mimalloc: 1.2–1.8× on parse, 2–3.5× on drop), which the planned arenas and interning target.
4. **React's cost is real but bounded.** For an invoice (S2) React adds ~0.2–0.3 ms per document (2.6–2.8× of the own runtime's 0.13–0.15 ms; React is ~71–75 % of the D path). For 10,000 element rows it adds 32–63 ms (1.3–1.4×) and ~15 MB JS heap. React renders on the JS thread, so these milliseconds block the event loop (S13); for S2 that is well under 1 ms.
5. **Data-driven tables decide large documents, not the path.** `Table data/columns` makes S4 6.6–22× faster in every path and brings React's overhead to 1–2 ms (14–19 %). The element-based table is the slow case in all paths.
6. **Stream API choice does not matter for speed.** `prerender` and `prerenderToNodeStream` are within noise of each other; feature detection is needed anyway because the Node build of React 19.0/19.1 lacks `prerender`.
7. **B brings no advantage.** The walker is about as fast as the own runtime (it shares the IR builder) but has no hooks, context or Suspense and fails with React-internal errors. Dropping B is confirmed.
8. **React's server markup is not a stable contract.** Between 19.0 and 19.3 the `useId` format, the abort markers (`$!` vs `$?` + `<template>` + `<script>`) and the shell-abort behavior (rejection vs empty prelude) changed. The parser therefore ignores unknown comments, rejects incomplete-render markers and every non-`rpdf-` element, and `renderToMarkup` fails on any `onError`. This held for both tested versions without version checks.
9. **The development build is a trap.** React's development build is ~5× slower on element-heavy documents.

## Recommendation

**Accept A + D for D-09 and keep D-07 as proposed.** The combination is viable and fast enough: identical IR, full React semantics, React 19.0–19.3, Node and Bun, and an overhead that is small for business documents (sub-millisecond for an invoice) and bounded for large ones, provided large tables use `data`/`columns`.

Reasons:

- D gives React and TanStack Start users real hooks, context and `use()`/Suspense through the app's own `react-dom`, with no version pinning and no global JSX changes; A keeps the zero-dependency, fastest path for Node/Bun services. Both share prop types and produce the same IR.
- The Rust side needs one extra module (`markup`) next to the JSON decoder; everything after decoding is shared.
- C would add a React-minor coupling for no functional gain; B adds nothing over A.

Implementation guidance for Phase 2/3:

1. `renderToPdf()` in `@rentnerkev/pdf/react`: namespace import of `react-dom/static`, feature detection (`prerender` when present, else `prerenderToNodeStream`), every `onError` rejects (with `componentStack`), `timeoutMs` with a ref'd timer plus `signal`, markup handed to Rust as UTF-8 bytes (no string round trip).
2. Components serialize props explicitly as in the spike: `class`/`style` through React, booleans as `''`, structured props as JSON attributes, element props as `<rpdf-slot>`, bytes and table data through a per-render registry provided by context and keyed by object identity.
3. Rust `markup` module: strict element/attribute vocabulary, tolerant comment handling, `INCOMPLETE_RENDER` for `$!`/`$?`, shared normalization with the JSON path; add a fuzz target (07 – Security) and index arenas plus class interning (D-11, D-08).
4. Shared prop types generic over the node type, with the type-level equality test and a scenario parity test in the product test suite.
5. Document `Table data/columns` as the default for large tables, `use()` (not `async` components) in the React path, and `NODE_ENV=production`.

Risks and mitigations:

| Risk                                                                                                             | Mitigation                                                                                                                                                                                                                                      |
| ---------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| React changes its server markup (markers, attribute serialization for custom elements) in a minor or in React 20 | Restricted dialect, strict parser, tolerant comments; CI matrix over the oldest supported 19.x, the latest 19.x and React's `canary`/`next` channel; fallback design: put all props into the registry and emit only an id attribute per element |
| Element-heavy React documents block the event loop for tens of milliseconds                                      | Data-driven tables, documentation, S13 measurement in Phase 3; offloading React rendering to a worker is possible later                                                                                                                         |
| `async` function components behave differently in future React versions                                          | Recommend `use()` in docs; keep the information check in CI                                                                                                                                                                                     |
| Spike numbers come from a loaded laptop                                                                          | Re-measure S2/S4/S12 for S14 on the benchmark machine (D-12) once the real engine exists                                                                                                                                                        |

Follow-ups outside this spike: the columnar data channel for `Table data` (Spike C) applies unchanged to the React side channel; Phase 3 verifies TanStack Start/Nitro bundling (D-23).
