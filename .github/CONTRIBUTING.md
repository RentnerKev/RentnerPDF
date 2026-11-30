# Contributing to RentnerPDF

Thanks for helping improve @rentnerkev/pdf. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

Read the [README](../README.md) and the [planning documents](../docs/planning/README.md), which record the architecture decisions. Search [existing issues](https://github.com/RentnerKev/RentnerPDF/issues) before opening a bug report or feature request. For larger API, IR or architecture changes, discuss the proposal in an issue first.

Report vulnerabilities privately using the [security policy](../SECURITY.md), never in a public issue.

## Local development

Fork the repository and create a branch such as `fix/table-page-break` or `feat/running-totals`. You need:

- Bun as declared in `package.json` (currently 1.4.5).
- Rust via [rustup](https://rustup.rs). The toolchain, components and the `wasm32-unknown-unknown` target are pinned in `core/rust-toolchain.toml`; rustup installs them on first use inside `core/`.

```bash
bun install --frozen-lockfile
bun run build:native:debug
bun run test
```

The repository follows the hybrid layout: TypeScript under `web/src`, the Rust workspace under `core/`, and all project commands in the root `package.json`. Tests for GitHub automation live in `.github/tests`.

Keep changes focused. Core crates forbid `unsafe` code and must not panic on user input. Add or update tests for changed behavior. Keep build output, native binaries and local credentials out of commits. The generated napi-rs loader in `web/src/native/` is committed; regenerate it with `bun run build:native:debug` instead of editing it.

## Verification

Run the checks relevant to your change:

```bash
bun run typecheck
bun run lint
bun run format:check
bun run rust:lint
bun run rust:test
bun run test
bun run test:automation
```

`bun run verify` runs the complete local suite, including the WASM build and packaging check. CI remains the source of required merge checks. If repository automation formats your changes, review its commit before merging. Long-running benchmarks and soak tests are reserved for release preparation or an explicit request.

## Pull requests

Use an English Conventional Commit title such as `fix: keep table headers on every page` or `feat: add running totals`. Explain the problem, resulting behavior, related issue, and checks performed. Call out compatibility changes and any checks you could not run. Keep unrelated refactors and dependency updates separate. Contributions are licensed under the repository's dual license, [MIT](../LICENSE-MIT) or [Apache-2.0](../LICENSE-APACHE), at the user's option.
