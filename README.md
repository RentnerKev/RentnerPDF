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
> RentnerPDF has finished its **Phase 0** decisions: the architecture is set, the engine itself is not built yet. There is no npm release yet and the API below is the planned target, not working code.

## Planned features

- **Native first:** Node-API binaries for Node.js and Bun that render off the event loop and scale across cores; WebAssembly as the fallback for browsers and edge runtimes.
- **React and Tailwind DX:** own zero-dependency JSX runtime, full React integration (hooks, context, Suspense), `className` with Tailwind v4 semantics, IntelliSense, `clsx`/`tailwind-merge` compatibility and shared design tokens.
- **Pagination built for business documents:** flexbox/grid, multi-page tables with repeated headers, running totals, keep rules, widows/orphans, headers and footers.
- **Standards:** PDF/A, PDF/UA-1 tagging and ZUGFeRD/Factur-X-ready attachments.
- **Supply-chain hygiene:** zero runtime dependencies, no install scripts, provenance for every package.

The architecture, decisions and roadmap are documented in [docs/planning](docs/planning/README.md).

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
