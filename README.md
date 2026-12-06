# RentnerPDF

<p align="center">
    <img src="assets/readme/banner.png" alt="RentnerPDF, a React PDF generator" width="100%">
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
> RentnerPDF `1.0.0` stabilizes the documented TypeScript API and IR v1 under SemVer. `@rentnerkev/pdf` bundles WebAssembly and declares an optional native package for each supported target. The worker engine, React preview, Vite plugin and `renderToStream()` are experimental. [Development](#development) · [Install](docs/usage.md#install) · [1.1.0 milestone](https://github.com/RentnerKev/RentnerPDF/milestone/1)

## Features

- **Three ways to write documents:** an own zero-dependency JSX runtime, React 19 components (`@rentnerkev/pdf/react` with hooks, context, `use()` and Suspense) or plain factory functions; all render byte-identical PDFs.
- **Tailwind styling:** `className` with Tailwind CSS v4 semantics and print units, your app's design tokens, IntelliSense, `clsx` and `tailwind-merge`.
- **Layout for business documents:** block, flex and grid; page templates with headers, footers, page numbers and letterheads; keep rules, widows and orphans, and diagnostics that explain every page break.
- **Tables:** element tables and data tables for 10,000+ rows with repeated headers, sums, running totals and number formats for amounts in cents.
- **Typography and languages:** bundled Noto Sans, font fallback, color emoji, variable fonts, right-to-left and complex scripts, hyphenation, justification and optimal line breaking.
- **Standards:** PDF/A-1 to PDF/A-4, tagged PDF/UA-1, letterheads from existing PDFs, custom XMP metadata and ZUGFeRD/Factur-X attachments, validated with veraPDF and Mustang in CI.
- **Engine:** a native addon that renders off the event loop on its own threads, batches with bounded memory, streams, cancellation, fonts added at run time and resource limits for untrusted input; a WebAssembly engine with the same output and a Web Worker preview for browsers.
- **Supply chain:** zero runtime dependencies, no install scripts.

## Performance

From the [benchmark report](docs/benchmarks.md): GitHub-hosted Linux runners with 4 vCPUs, Node.js 24, 03.12.2026, against React-PDF 4.9.2 and pdfmake 0.3.15. The numbers shown passed the same correctness gate.

| Focus area                                          | RentnerPDF           | pdfmake             | React-PDF           |
| --------------------------------------------------- | -------------------- | ------------------- | ------------------- |
| Mass generation: 10,000 invoices on 4 workers       | 943 docs/s, 203 MiB  | 75 docs/s, 1.23 GiB | 60 docs/s, 7.59 GiB |
| Event loop while serving invoices: timer drift p99  | 3.8 ms at 749 PDFs/s | 323 ms at 27 PDFs/s | 457 ms at 20 PDFs/s |
| 500-page statement, 24,000 rows with running totals | 798 ms, 642 MiB      | not supported       | not supported       |
| 100-page text report                                | 108 ms, 204 MiB      | 681 ms, 589 MiB     | 3.04 s, 1.69 GiB    |

The report also covers the WebAssembly engine, cases where another library wins, and how to reproduce each number.

## Requirements

- Node.js 22.14+ or Bun 1.4+; React 19 only for `@rentnerkev/pdf/react`.
- Native engines for Windows and Linux (x64 and arm64; glibc and musl). macOS and browsers use the WebAssembly engine.

What CI checks on which runtime, platform and framework: [compatibility](docs/usage.md#compatibility).

## Quick start

Write a document as components with the own JSX runtime (no React needed) and render it to a `Uint8Array`:

<!-- snippet: web/src/tests/docs/usage/quick-start.tsx#quick-start -->

```tsx
/** @jsxImportSource @rentnerkev/pdf */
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

- **JSX setup:** the per-file pragma above, or `"jsx": "react-jsx"` and `"jsxImportSource": "@rentnerkev/pdf"` in a tsconfig.
- **React projects** import the same components from `@rentnerkev/pdf/react` and render with `renderToPdf()`.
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
| [Benchmarks](docs/benchmarks.md)                                                                                                                 | Every scenario against React-PDF and pdfmake, how to reproduce it; re-measured weekly                          |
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
