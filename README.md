# RentnerPDF

<p align="center">
    <img src="assets/readme/banner.svg" alt="RentnerPDF, PDF engine for JavaScript and TypeScript" width="100%">
</p>

> Native speed. TypeScript simplicity.

<p>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml/badge.svg?branch=main" alt="CodeQL"></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/RentnerKev/RentnerPDF"><img src="https://api.scorecard.dev/projects/github.com/RentnerKev/RentnerPDF/badge" alt="OpenSSF Scorecard"></a>
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

RentnerPDF is a PDF engine for JavaScript and TypeScript with a Rust core. Describe documents with React-style components and Tailwind-style `className` utilities; the engine lays them out with real pagination and writes standards-ready PDFs – natively on Node.js and Bun, and via WebAssembly on macOS and in browsers.

> [!IMPORTANT]
> RentnerPDF 1.1.0 adds EN 16931 e-invoices, fillable form fields and optional external PAdES signing. The npm package bundles WebAssembly and installs the matching optional native addon. The documented TypeScript API and IR v1 follow SemVer. The worker APIs, React preview, Vite plugin and `renderToStream()` are experimental. [Release notes](CHANGELOG.md#v110) · [Install](docs/usage.md#install)

## Features

- **Three ways to write documents:** an own zero-dependency JSX runtime, React 19 components (`@rentnerkev/pdf/react` with hooks, context, `use()` and Suspense) or plain factory functions; all render byte-identical PDFs.
- **Tailwind styling:** `className` with Tailwind CSS v4 semantics and print units, your app's design tokens, IntelliSense, `clsx` and `tailwind-merge`.
- **Layout for business documents** with block, flex and grid, page templates, letterheads, tables of contents and page references. Keep rules and page-break diagnostics give you control over pagination.
- **Tables** for 10,000+ rows with custom cells, split rows, repeated headers, running totals and number formats for amounts in cents.
- **Typography and languages:** bundled Noto Sans, font fallback, color emoji, variable fonts, right-to-left and complex scripts, hyphenation, justification and optimal line breaking.
- **Standards** include PDF/A-1 through PDF/A-4, tagged PDF/UA-1, Factur-X and XRechnung CII or UBL. CI validates output with veraPDF, Mustang and KoSIT.
- **Engine:** a native addon that renders off the event loop on its own threads, batches with bounded memory, streams, cancellation, fonts added at run time and resource limits for untrusted input; a WebAssembly engine with the same output and a Web Worker preview for browsers.
- **Packaging** uses first-party native addons and bundles WebAssembly. Rendering requires no third-party runtime dependencies or install scripts.

## Performance

Measured on December 6, 2026 on GitHub-hosted Linux runners with 4 vCPUs and Node.js 24.22.3. The native RentnerPDF build at `473b2ea` ran against pdfmake 0.3.15 and React-PDF 4.9.2. Each row used the same runner for all libraries, and the measured outputs passed the same PDF correctness checks. [Benchmark run and raw results](https://github.com/RentnerKev/RentnerPDF/actions/runs/47594480591)

| Focus area                                          | RentnerPDF              | pdfmake             | React-PDF           |
| --------------------------------------------------- | ----------------------- | ------------------- | ------------------- |
| Mass generation, 10,000 invoices on 4 workers       | 1,212 docs/s, 187 MiB   | 89 docs/s, 1.30 GiB | 74 docs/s, 7.37 GiB |
| Event loop while serving invoices, timer drift p99  | 3.16 ms at 1,354 PDFs/s | 198 ms at 42 PDFs/s | 280 ms at 34 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 767 ms, 432 MiB         | Not supported       | Not supported       |
| 100-page text report                                | 87.5 ms, 192 MiB        | 707 ms, 589 MiB     | 3.02 s, 1.85 GiB    |

The [December 3 benchmark report](docs/benchmarks.md) covers more scenarios, WebAssembly and how to reproduce the measurements.

## Requirements

- Node.js 22.14+ or Bun 1.4+; React 19 only for `@rentnerkev/pdf/react`.
- Native engines for Windows and Linux (x64 and arm64; glibc and musl). macOS and browsers use the WebAssembly engine.

What CI checks on which runtime, platform and framework: [compatibility](docs/usage.md#compatibility).

## Quick start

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

## Documentation

| Guide                                                                                                                                            | Content                                                                                                        |
| ------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------------------------------------------------------------- |
| [Usage guide](docs/usage.md)                                                                                                                     | Install, engine, components, styling, tables, templates, typography, standards, accessibility, browser preview |
| [Compatibility](docs/usage.md#compatibility)                                                                                                     | Runtimes, platforms, frameworks and what CI verifies for each                                                  |
| [Limits](docs/usage.md#limits)                                                                                                                   | Resource limits for untrusted input and what is not supported yet                                              |
| Migrating from [React-PDF](docs/migrating-from-react-pdf.md), [pdfmake](docs/migrating-from-pdfmake.md), [PDFKit](docs/migrating-from-pdfkit.md) | Concept mappings, side-by-side examples, what has no equivalent                                                |
| [Recipes](docs/recipes/README.md)                                                                                                                | Node.js, Bun, TanStack Start, Next.js, ZUGFeRD/Factur-X invoices                                               |
| [Tailwind support matrix](docs/tailwind-support.md)                                                                                              | Every utility and what it does on paper                                                                        |
| [Benchmarks](docs/benchmarks.md)                                                                                                                 | Full benchmark across libraries and engines, with reproduction steps                                           |
| [IR versioning](docs/usage.md#ir-versioning)                                                                                                     | IR compatibility, validation, and evolution                                                                    |
| [Local documentation for tools](docs/usage.md#local-documentation-for-tools)                                                                     | `@rentnerkev/pdf/ai`: guides and declarations of the installed version for AI agents                           |

The [playground](docs/usage.md#playground) is a local JSX editor with a live PDF preview: `bun run build:wasm`, then `bun run playground:dev`.

## AI and MCP access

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

## Development

Requirements: [Bun](https://bun.com) 1.4.5 and [rustup](https://rustup.rs). The Rust toolchain is pinned in `core/rust-toolchain.toml`.

```bash
bun install --frozen-lockfile
cargo install wasm-bindgen-cli --version 0.2.130 --locked
bun run build:native:debug
bun run build:wasm:debug
bun run test
bun run verify
```

The WebAssembly tests load the local build from `bun run build:wasm` (wasm-bindgen must match the version in `core/Cargo.lock`).

| Path             | Content                                                                                              |
| ---------------- | ---------------------------------------------------------------------------------------------------- |
| `web/src`        | TypeScript package source and tests                                                                  |
| `web/playground` | Local playground app (React UI, examples): `bun run playground:dev`, `bun run playground:build`      |
| `core/`          | Rust workspace: `rentnerpdf` (engine), `rentnerpdf-napi` (Node-API), `rentnerpdf-wasm` (WebAssembly) |
| `.github/`       | Workflows, automation scripts and their tests                                                        |
| `docs`           | Usage guide, migration guides, recipes, Tailwind support matrix, benchmarks                          |

See [CONTRIBUTING](.github/CONTRIBUTING.md) for the full workflow.

## Security and support

- [Security policy](SECURITY.md) – report vulnerabilities privately.
- [Support](.github/SUPPORT.md) and [Code of Conduct](.github/CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE) © RentnerKev
