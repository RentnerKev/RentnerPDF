<h1 align="center">
    <img src="banner.svg" alt="RentnerPDF, PDF engine for JavaScript and TypeScript" width="100%">
</h1>

<p>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml/badge.svg?branch=main" alt="CodeQL"></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/RentnerKev/RentnerPDF"><img src="https://api.scorecard.dev/projects/github.com/RentnerKev/RentnerPDF/badge" alt="OpenSSF Scorecard"></a>
    <a href="https://www.bestpractices.dev/projects/18277"><img src="https://www.bestpractices.dev/projects/18277/badge" alt="OpenSSF Best Practices"></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

RentnerPDF is a PDF engine for JavaScript and TypeScript with a Rust core. Build paginated PDFs with React-style components and Tailwind-style `className` utilities. Render natively on Windows and Linux with Node.js or Bun, or use WebAssembly on macOS and in the browser.

## Performance

| Focus area                                          | RentnerPDF v1.3.2        | RentnerPDF v1.3.3        | Change | pdfmake                 | React-PDF               |
| --------------------------------------------------- | ------------------------ | ------------------------ | ------ | ----------------------- | ----------------------- |
| 10,000 invoices, 4 concurrent renders               | 1863.3 docs/s, 126.2 MiB | 1883.8 docs/s, 125.3 MiB | +1.1%  | 91.3 docs/s, 1.22 GiB   | 73.0 docs/s, 7.29 GiB   |
| HTTP invoice server, timer drift p99                | 0.91 ms at 3895.1 PDFs/s | 0.97 ms at 3888.0 PDFs/s | +7.3%  | 156.6 ms at 44.8 PDFs/s | 194.9 ms at 34.2 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 252.1 ms, 325.7 MiB      | 258.6 ms, 311.0 MiB      | +2.6%  | Not supported           | Not supported           |
| 100-page text report                                | 30.3 ms, 180.0 MiB       | 30.7 ms, 181.4 MiB       | +1.5%  | 760.1 ms, 565.5 MiB     | 3217.4 ms, 1.02 GiB     |

### PDF viewers

| First visible page · median / p90           | RentnerPDF     | Chromium iframe | React-PDF 11.1.0 | PDF.js 6.5.438 |
| ------------------------------------------- | -------------- | --------------- | ---------------- | -------------- |
| 1-page invoice                              | 147 / 168 ms   | 224 / 254 ms    | 213 / 226 ms     | 173 / 185 ms   |
| 100-page text report                        | 173 / 191 ms   | 328 / 345 ms    | 209 / 227 ms     | 180 / 187 ms   |
| 500-page statement                          | 193 / 203 ms   | 345 / 367 ms    | 226 / 238 ms     | 190 / 200 ms   |
| 100-page text report by pdfmake             | 201 / 206 ms   | 343 / 355 ms    | 237 / 242 ms     | 202 / 212 ms   |
| 1-page invoice, 10 Mbit/s                   | 619 / 624 ms   | 285 / 290 ms    | 787 / 800 ms     | 672 / 677 ms   |
| 100-page text report, 10 Mbit/s             | 742 / 755 ms   | 456 / 461 ms    | 973 / 976 ms     | 859 / 863 ms   |
| 500-page statement, 10 Mbit/s               | 822 / 826 ms   | 1549 / 1560 ms  | 1115 / 1128 ms   | 1001 / 1005 ms |
| 100-page text report by pdfmake, 10 Mbit/s  | 1174 / 1185 ms | 781 / 802 ms    | 1426 / 1432 ms   | 1313 / 1329 ms |
| 1-page invoice, 10 Mbit/s, preload hint     | 554 / 555 ms   | –               | 706 / 726 ms     | 608 / 610 ms   |
| 500-page statement, 10 Mbit/s, preload hint | 753 / 758 ms   | –               | 1037 / 1041 ms   | 938 / 943 ms   |
| 1-page invoice, 10 Mbit/s, second visit     | 190 / 197 ms   | 300 / 309 ms    | 256 / 268 ms     | 221 / 236 ms   |
| 500-page statement, 10 Mbit/s, second visit | 461 / 476 ms   | 1554 / 1572 ms  | 575 / 594 ms     | 548 / 558 ms   |

Chromium 159 · 12 fresh browser contexts per cell · Includes viewer startup and PDF transfer, over localhost or a simulated connection with 10 Mbit/s and 50 ms per request. A preload hint names the engine of RentnerPDF or the worker of PDF.js in the page. On a second visit, the browser has the code of the viewer but not the PDF.

| Drawing a page · median / p90         | RentnerPDF     | PDF.js 6.5.438 |
| ------------------------------------- | -------------- | -------------- |
| 100-page text report, 100%            | 4.8 / 5.0 ms   | 6.6 / 6.7 ms   |
| 100-page text report, 200%            | 10.7 / 10.8 ms | 9.8 / 10.0 ms  |
| 500-page statement, 100%              | 4.5 / 4.7 ms   | 6.7 / 6.9 ms   |
| 500-page statement, 200%              | 10.5 / 10.6 ms | 9.4 / 9.6 ms   |
| 100-page text report by pdfmake, 100% | 7.5 / 7.8 ms   | 11.3 / 11.8 ms |
| 100-page text report by pdfmake, 200% | 13.8 / 14.1 ms | 14.1 / 14.7 ms |

Mean of 40 pages in a row through the API of each package, without a cache of drawn pages. 200% is the size for a sharp display. React-PDF draws with PDF.js.

[Generation results](docs/benchmarks.md) · [Viewer samples](benchmarks/references/viewer.json)

## Quick start

Use Node.js 22.14+ or Bun 1.4+. The `@rentnerkev/pdf/react` entry requires React 19. [Compatibility](docs/usage.md#compatibility)

Install the package and configure RentnerPDF's JSX runtime in your project.

```sh
npm install @rentnerkev/pdf
```

Add these compiler options to `tsconfig.json`.

```json
{
    "compilerOptions": {
        "jsx": "react-jsx",
        "jsxImportSource": "@rentnerkev/pdf"
    }
}
```

Save this example as `invoice.tsx`.

<!-- snippet: web/src/tests/docs/usage/quick-start.tsx#quick-start -->

```tsx
import { writeFile } from 'node:fs/promises'
import { Document, Page, render, Text, View } from '@rentnerkev/pdf'

function Invoice({ number, total }: { number: string; total: string }) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <View className="mb-8 flex justify-between">
                    <Text role="h1" className="text-2xl font-bold">
                        Invoice {number}
                    </Text>
                    <Text className="text-gray-500">Muster GmbH</Text>
                </View>
                <Text>Total: {total}</Text>
            </Page>
        </Document>
    )
}

const pdf = await render(<Invoice number="2026-001" total="1.234,56 €" />)
await writeFile('invoice.pdf', pdf)
```

Run `bun invoice.tsx` to write `invoice.pdf`. For Node.js, compile the TSX first as shown in the [Node.js recipe](docs/recipes/node-and-bun.md#nodejs).

- **React projects** use their existing JSX configuration. Import components from `@rentnerkev/pdf/react` and render with `renderToPdf()`.
- **Plain TypeScript** can build the same documents with the [factory functions](docs/usage.md#factories).
- **PDFs in a React app:** the [Next.js example](examples/nextjs/README.md) and the [TanStack Start example](examples/tanstack-start/README.md) open an existing PDF and show a live preview of an invoice while you edit it.
- **Your fonts, theme and limits:** create one engine per process with `createEngine({ fonts, theme })` and call `engine.render()`.

## Features

- **Three ways to write documents:** an own zero-dependency JSX runtime, React 19 components (`@rentnerkev/pdf/react` with hooks, context, `use()` and Suspense) or plain factory functions; all render byte-identical PDFs.
- **Tailwind styling:** `className` with Tailwind CSS v4 semantics and print units, your app's design tokens, IntelliSense, `clsx` and `tailwind-merge`.
- **Layout for business documents** with block, flex and grid, page templates, letterheads, tables of contents and page references. Keep rules and page-break diagnostics give you control over pagination.
- **Tables** for 10,000+ rows with custom cells, split rows, repeated headers, running totals and number formats for amounts in cents.
- **Typography and languages:** [styled inline text and links](docs/usage.md#inline-text), bundled Noto Sans, font fallback, color emoji, variable fonts, right-to-left and complex scripts, hyphenation, justification and optimal line breaking.
- **Standards** include PDF/A-1 through PDF/A-4, tagged PDF/UA-1, Factur-X and XRechnung CII or UBL. CI validates output with veraPDF, Mustang and KoSIT.
- **Image diagnostics** report pixel dimensions, effective resolution and embedded bytes for each raster placement in `renderDetailed()`.
- **Engine:** a native addon that renders off the event loop on its own threads, batches with bounded memory, streams, cancellation, fonts added at run time and resource limits for untrusted input; a WebAssembly engine with the same output in browsers.
- **[Live preview](docs/usage.md#live-preview):** a React component that shows the pages while a document is edited, laid out by a server route or in a Web Worker, with the line breaks and page breaks of the PDF.
- **[Merging](docs/usage.md#merge-pdfs):** several PDFs in one, whole or with selected pages. Form fields with the same name keep their own values. Available in code and in the PDF viewer.
- **[Page export](docs/usage.md#export-pages-of-a-pdf):** selected pages of an existing PDF in a new one, in any order and turned if needed, with their text, vector graphics, links and form fields. Available in code and in the PDF viewer.
- **[Highlights and comments](docs/usage.md#highlights-and-comments):** readers mark text and add comments in the PDF viewer, and the downloaded PDF contains them for other PDF programs.
- **[E-invoices](docs/usage.md#e-invoices):** write Factur-X, ZUGFeRD and XRechnung from one invoice model. Read and validate received invoices against EN 16931 and XRechnung 3.0.2 on servers and in browsers, with a JSON report. The PDF viewer shows the invoice beside its pages, compares the two and opens XRechnung files on their own, in English or German ([recipe](docs/recipes/invoice-viewer.md)).
- **Packaging** uses first-party native addons and bundles WebAssembly. Rendering requires no third-party runtime dependencies or install scripts.

## AI & MCP

AI agents and local tools read the installed version through `@rentnerkev/pdf/ai`: the README, the usage guide, package metadata and the public TypeScript declarations, without loading an engine or React and without network access. [Local documentation for tools](docs/usage.md#local-documentation-for-tools) shows the five read-only helpers. Keep the entry in Node.js or Bun tooling.

The [RentnerPackages website](https://packages.rentner.dev/docs/pdf) also serves the RentnerPDF documentation through a public read-only MCP server and [llms.txt](https://packages.rentner.dev/llms.txt). It needs no account and uses the website's documentation snapshot; prefer the installed `/ai` entry when the versions differ.

```json
{
    "mcpServers": {
        "rentnerPackages": {
            "url": "https://packages.rentner.dev/mcp"
        }
    }
}
```

## Documentation

| Guide                                                                                                                                            | Content                                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------- |
| [Usage guide](docs/usage.md)                                                                                                                     | Install, engine, components, styling, tables, templates, typography, standards, accessibility, browser preview |
| [Compatibility](docs/usage.md#compatibility)                                                                                                     | Runtimes, platforms, frameworks and what CI verifies for each                                                  |
| [Limits](docs/usage.md#limits)                                                                                                                   | Resource limits for untrusted input and what is not supported yet                                              |
| Migrating from [React-PDF](docs/migrating-from-react-pdf.md), [pdfmake](docs/migrating-from-pdfmake.md), [PDFKit](docs/migrating-from-pdfkit.md) | Concept mappings, side-by-side examples, what has no equivalent                                                |
| [Next.js example](examples/nextjs/README.md)                                                                                                     | A runnable app with the PDF viewer and a live preview, with pages from the server or the browser               |
| [TanStack Start example](examples/tanstack-start/README.md)                                                                                      | The same app with TanStack Start, Vite and Nitro                                                               |
| [Recipes](docs/recipes/README.md)                                                                                                                | Node.js, Bun, TanStack Start, Next.js, e-invoices on servers and in the viewer                                 |
| [Tailwind support matrix](docs/tailwind-support.md)                                                                                              | Every utility and what it does on paper                                                                        |
| [Release notes](CHANGELOG.md)                                                                                                                    | Features, performance changes and fixes by version                                                             |
| [Benchmarks](docs/benchmarks.md)                                                                                                                 | Paired release benchmarks across native and WebAssembly engines                                                |
| [IR versioning](docs/usage.md#ir-versioning)                                                                                                     | IR compatibility, validation, and evolution                                                                    |
| [Local documentation for tools](docs/usage.md#local-documentation-for-tools)                                                                     | `@rentnerkev/pdf/ai`: guides and declarations of the installed version for AI agents                           |

The [playground](docs/usage.md#playground) is a local JSX editor with a live PDF preview: `bun run build:wasm`, then `bun run playground:dev`.

## Development

Requirements: [Bun](https://bun.com) 1.5.0 and [rustup](https://rustup.rs). The Rust toolchain is pinned in `core/rust-toolchain.toml`.

```bash
bun install --frozen-lockfile
bun run build:native:debug
bun run build:wasm:debug
bun run test
bun run verify
```

The WebAssembly tests load the local build from `bun run build:wasm`.

| Path             | Content                                                                                         |
| ---------------- | ----------------------------------------------------------------------------------------------- |
| `web/src`        | TypeScript package source and tests                                                             |
| `web/playground` | Local playground app (React UI, examples): `bun run playground:dev`, `bun run playground:build` |
| `core/`          | `rentnerpdf` engine with Node-API and WebAssembly bindings                                      |
| `.github/`       | Workflows, automation scripts and their tests                                                   |
| `docs`           | Usage guide, migration guides, recipes, Tailwind support matrix, benchmarks                     |

See the [architecture](docs/architecture.md) for how the parts work together and [CONTRIBUTING](.github/CONTRIBUTING.md) for the full workflow.

## Security & Support

- [Security policy](SECURITY.md) – report vulnerabilities privately.
- [Security model](docs/security-model.md) – untrusted input, trust boundaries and known risks.
- [Governance](.github/GOVERNANCE.md) and [roadmap](docs/roadmap.md).
- [Support](.github/SUPPORT.md) and [Code of Conduct](.github/CODE_OF_CONDUCT.md).
- [Verify release signatures](.github/AUTOMATION.md#verify-release-signatures).

## License

[MIT](LICENSE) © RentnerKev
