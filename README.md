# RentnerPDF

<p align="center">
    <img src="assets/readme/banner.png" alt="RentnerPDF, a React PDF generator" width="100%">
</p>

> Native speed. TypeScript simplicity.

<p>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI"></a>
    <a href="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml"><img src="https://github.com/RentnerKev/RentnerPDF/actions/workflows/codeql.yml/badge.svg?branch=main" alt="CodeQL"></a>
    <a href="https://scorecard.dev/viewer/?uri=github.com/RentnerKev/RentnerPDF"><img src="https://api.scorecard.dev/projects/github.com/RentnerKev/RentnerPDF/badge" alt="OpenSSF Scorecard"></a>
    <img src="https://img.shields.io/badge/status-early_development-orange" alt="Status: early development">
    <a href="./LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue" alt="MIT license"></a>
</p>

RentnerPDF is a PDF engine for JavaScript and TypeScript with a Rust core. Describe documents with React-style components and Tailwind-style `className` utilities; the engine lays them out with real pagination and writes standards-ready PDFs – natively on Node.js and Bun, and via WebAssembly in browsers and on Cloudflare Workers.

> [!IMPORTANT]
> RentnerPDF is in **Phase 1** (pre-release). The engine already renders documents written in JSX or with the factories: pages, views and wrapped text styled with Tailwind classes, with the bundled Noto Sans fonts. Flex/grid layout, pagination, images and tables are in progress. There is **no npm release yet**; to try it, build it from source (see [Development](#development)).

## Planned features

- **Native first:** Node-API binaries for Node.js and Bun that render off the event loop and scale across cores; WebAssembly as the fallback for browsers and edge runtimes.
- **React and Tailwind DX:** own zero-dependency JSX runtime, full React integration (hooks, context, Suspense), `className` with Tailwind v4 semantics, IntelliSense, `clsx`/`tailwind-merge` compatibility and shared design tokens.
- **Pagination built for business documents:** flexbox/grid, multi-page tables with repeated headers, running totals, keep rules, widows/orphans, headers and footers.
- **Standards:** PDF/A, PDF/UA-1 tagging and ZUGFeRD/Factur-X-ready attachments.
- **Supply-chain hygiene:** zero runtime dependencies, no install scripts, provenance for every package.

The architecture, decisions and roadmap are documented in [docs/planning](docs/planning/README.md).

## Quick start (pre-release)

Write documents as components with the own JSX runtime (no React needed) and render them to a `Uint8Array`:

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import {
    createContext,
    Document,
    Page,
    render,
    Text,
    useContext,
    View,
} from '@rentnerkev/pdf'

const Accent = createContext('text-teal-700')

function Heading({ children }: { children: string }) {
    const accent = useContext(Accent)
    return (
        <Text role="h1" className={`text-2xl font-bold ${accent}`}>
            {children}
        </Text>
    )
}

// Components run inside render(), so they may be async and load their data.
async function Invoice({ id }: { id: string }) {
    const invoice = await loadInvoice(id)
    return (
        <Document title={`Invoice ${invoice.number}`} lang="de-DE">
            <Page size="A4" className="p-page">
                <Heading>{`Invoice ${invoice.number}`}</Heading>
                <View className="mt-4">
                    <Text className="text-sm text-gray-600">
                        Customer: {invoice.customer}
                    </Text>
                </View>
            </Page>
        </Document>
    )
}

const pdf: Uint8Array = await render(<Invoice id="2026-001" />)
```

- **JSX setup:** the per-file pragma above, or `"jsx": "react-jsx"` and `"jsxImportSource": "@rentnerkev/pdf"` in a tsconfig (for example for a `pdf/` folder). The development runtime (`react-jsxdev`, Bun's default) records where each element was written, so errors and warnings point at your JSX.
- **Engines:** `render()` lazily creates and reuses a default engine. For your own fonts or `strict` class checking, create one with `createEngine({ fonts, strict })` and call `engine.render()`, `engine.renderDetailed()` (page count and warnings) or `engine.renderSync()` (synchronous components only).
- **Context:** `createContext`/`useContext` work like in React. In an `async` component, read context before the first `await`.
- **Text:** `Text` concatenates strings and numbers; nested elements inside `Text` are not supported yet.
- **Without JSX:** the factories build the same document: `document({ title }, [page({ size: 'A4' }, [text({ className: 'text-2xl' }, 'Invoice')])])`. `renderToIr(element)` returns that IR for logging and snapshots.

## Development

Requirements: [Bun](https://bun.com) 1.4.5 and [rustup](https://rustup.rs). The Rust toolchain is pinned in `core/rust-toolchain.toml`.

```bash
bun install --frozen-lockfile
bun run build:native:debug
bun run test
bun run verify
```

| Path            | Content                                                                                              |
| --------------- | ---------------------------------------------------------------------------------------------------- |
| `web/src`       | TypeScript package source and tests                                                                  |
| `core/`         | Rust workspace: `rentnerpdf` (engine), `rentnerpdf-napi` (Node-API), `rentnerpdf-wasm` (WebAssembly) |
| `.github/`      | Workflows, automation scripts and their tests                                                        |
| `docs/planning` | Architecture and planning documents                                                                  |

See [CONTRIBUTING](.github/CONTRIBUTING.md) for the full workflow.

## Security and support

- [Security policy](SECURITY.md) – report vulnerabilities privately.
- [Support](.github/SUPPORT.md) and [Code of Conduct](.github/CODE_OF_CONDUCT.md).

## License

[MIT](LICENSE) © RentnerKev
