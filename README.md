<h1 align="center">
    <img src="assets/readme/banner.svg" alt="RentnerPDF, PDF engine for JavaScript and TypeScript" width="100%">
</h1>

<p>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml/badge.svg?branch=main" alt="CodeQL"></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/RentnerKev/RentnerPDF"><img src="https://api.scorecard.dev/projects/github.com/RentnerKev/RentnerPDF/badge" alt="OpenSSF Scorecard"></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

RentnerPDF is a PDF engine for JavaScript and TypeScript with a Rust core. Build paginated PDFs with React-style components and Tailwind-style `className` utilities. Render natively on Windows and Linux with Node.js or Bun, or use WebAssembly on macOS and in the browser.

## Performance

The RentnerPDF columns use the published v1.2.0 results and the v1.2.1 candidate run. Change across runs compares invoice throughput, timer drift p99 and the warm median for the two documents. The reference columns retain the published measurements for pdfmake 0.3.15 and React-PDF 4.9.2 on Node.js 24.22.3. Memory figures show peak RSS. [v1.2.0 (`d4f6821`)](https://github.com/RentnerKev/RentnerPDF/commit/d4f682179b2e5f7839e721d87301ca3a51e75e52) · [v1.2.1 (`21b348e`)](https://github.com/RentnerKev/RentnerPDF/commit/21b348e11bfa350432bbbba5a1f8a4d5a16dac11) · [Published baseline run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48092970123) · [Benchmark run](https://github.com/RentnerKev/RentnerPDF/actions/runs/48531847623) · [Reference measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

| Focus area                                          | RentnerPDF v1.2.0        | RentnerPDF v1.2.1        | Change across runs | pdfmake             | React-PDF           |
| --------------------------------------------------- | ------------------------ | ------------------------ | ------------------ | ------------------- | ------------------- |
| 10,000 invoices, 4 concurrent renders               | 1339.8 docs/s, 130.8 MiB | 1620.8 docs/s, 129.6 MiB | +21.0%             | 89 docs/s, 1.30 GiB | 74 docs/s, 7.37 GiB |
| HTTP invoice server, timer drift p99                | 1.88 ms at 2584.3 PDFs/s | 2.86 ms at 1896.9 PDFs/s | +51.6%             | 198 ms at 42 PDFs/s | 280 ms at 34 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 404.2 ms, 337.7 MiB      | 323.7 ms, 327.1 MiB      | -19.9%             | Not supported       | Not supported       |
| 100-page text report                                | 49.0 ms, 184.3 MiB       | 36.5 ms, 176.6 MiB       | -25.4%             | 707 ms, 589 MiB     | 3.02 s, 1.85 GiB    |

The +51.6% in the S13 row compares p99 timer drift between separate runner sessions. In six paired measurements on each of two four-vCPU AMD EPYC 9V45 runners, v1.2.1 delivered median throughput gains of 19.1% and 17.4% with the native engine on Node.js 24.23.0. Median p99 timer drift fell from 1.33 to 1.11 ms and from 1.26 to 1.07 ms. [Paired S13 measurements](https://github.com/RentnerKev/RentnerPDF/actions/runs/48536844471)

For the original AMD EPYC 9V74 runner, the v1.2.1 **throughput projection is about 3,050 PDFs/s**, assuming the relative gain from the paired test carries over to that CPU.

[All scenarios, native and WebAssembly results on Node.js and Bun, raw data and reproduction steps](docs/benchmarks.md)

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
- **Your fonts, theme and limits:** create one engine per process with `createEngine({ fonts, theme })` and call `engine.render()`.

## Features

- **Three ways to write documents:** an own zero-dependency JSX runtime, React 19 components (`@rentnerkev/pdf/react` with hooks, context, `use()` and Suspense) or plain factory functions; all render byte-identical PDFs.
- **Tailwind styling:** `className` with Tailwind CSS v4 semantics and print units, your app's design tokens, IntelliSense, `clsx` and `tailwind-merge`.
- **Layout for business documents** with block, flex and grid, page templates, letterheads, tables of contents and page references. Keep rules and page-break diagnostics give you control over pagination.
- **Tables** for 10,000+ rows with custom cells, split rows, repeated headers, running totals and number formats for amounts in cents.
- **Typography and languages:** [styled inline text and links](docs/usage.md#inline-text), bundled Noto Sans, font fallback, color emoji, variable fonts, right-to-left and complex scripts, hyphenation, justification and optimal line breaking.
- **Standards** include PDF/A-1 through PDF/A-4, tagged PDF/UA-1, Factur-X and XRechnung CII or UBL. CI validates output with veraPDF, Mustang and KoSIT.
- **Image diagnostics** report pixel dimensions, effective resolution and embedded bytes for each raster placement in `renderDetailed()`.
- **Engine:** a native addon that renders off the event loop on its own threads, batches with bounded memory, streams, cancellation, fonts added at run time and resource limits for untrusted input; a WebAssembly engine with the same output and a Web Worker preview for browsers.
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
| [Recipes](docs/recipes/README.md)                                                                                                                | Node.js, Bun, TanStack Start, Next.js, ZUGFeRD/Factur-X invoices                                               |
| [Tailwind support matrix](docs/tailwind-support.md)                                                                                              | Every utility and what it does on paper                                                                        |
| [Release notes](CHANGELOG.md)                                                                                                                    | Features, performance changes and fixes by version                                                             |
| [Benchmarks](docs/benchmarks.md)                                                                                                                 | Paired release benchmarks across native and WebAssembly engines                                                |
| [IR versioning](docs/usage.md#ir-versioning)                                                                                                     | IR compatibility, validation, and evolution                                                                    |
| [Local documentation for tools](docs/usage.md#local-documentation-for-tools)                                                                     | `@rentnerkev/pdf/ai`: guides and declarations of the installed version for AI agents                           |

The [playground](docs/usage.md#playground) is a local JSX editor with a live PDF preview: `bun run build:wasm`, then `bun run playground:dev`.

## Development

Requirements: [Bun](https://bun.com) 1.4.5 and [rustup](https://rustup.rs). The Rust toolchain is pinned in `core/rust-toolchain.toml`.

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

See [CONTRIBUTING](.github/CONTRIBUTING.md) for the full workflow.

## Security & Support

- [Security policy](SECURITY.md) – report vulnerabilities privately.
- [Support](.github/SUPPORT.md) and [Code of Conduct](.github/CODE_OF_CONDUCT.md).
- [Verify release signatures](.github/AUTOMATION.md#verify-release-signatures).

## License

[MIT](LICENSE) © RentnerKev
