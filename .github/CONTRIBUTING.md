# Contributing to RentnerPDF

Thanks for helping improve @rentnerkev/pdf. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

Read the [README](../README.md), [usage guide](../docs/usage.md) and [repository automation guide](AUTOMATION.md). Search [existing issues](https://github.com/RentnerKev/RentnerPDF/issues) before opening a bug report or feature request. For larger API, IR or architecture changes, discuss the proposal in an issue first.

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

Keep changes focused. Engine modules forbid `unsafe`. The native worker pool carries narrowly scoped exceptions for borrowed callbacks. User input must never cause a panic. Add or update tests for changed behavior. Keep build output, native binaries and local credentials out of commits. The native module is loaded by the TypeScript loader in `web/src/native/loader.ts`. The in-tree Node-API binding's TypeScript declarations live in `web/src/native/binding.generated.d.ts`. The TypeScript IR types in `web/src/ir/ir.generated.ts` come from the Rust types in `core/crates/rentnerpdf/src/ir.rs`; regenerate them with `bun run ir:generate`. Test inputs shared by Rust and TypeScript live in `fixtures/`. The bundled default font family lives in `web/src/fonts`; its files are unmodified upstream files whose URLs and SHA-256 hashes are recorded in `sources.json` and checked by the tests. Rust behavior tests live in each crate's `tests/`; the private `className` parser, cascade, color and theme algorithms in `core/crates/rentnerpdf/src/style` have colocated tests in `src/style/tests/`. Pagination internals in `src/layout` have colocated scenario and property tests in `src/layout/tests/`; CI runs 64 random documents per property, and `PROPTEST_CASES=2000 cargo test --release -p rentnerpdf --lib layout::tests::properties` (from `core/`) runs more locally. Tailwind's `theme.css` in `core/crates/rentnerpdf/assets/theme/` is embedded unchanged; update it only by copying the file of a new Tailwind release.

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

### Rendering output: corpus, snapshots, visual and determinism suites

The documents in `web/src/tests/corpus` (written with the public JSX API, placeholder data only) are the output corpus. `bun run fixtures:generate` writes their IR to `fixtures/documents/<name>.json` and the image files a document uses to `<name>.assets.json` (images come from `fixtures/images` through `corpusImage()`), which the Rust suites read; `bun run test` fails when the committed files drift from the JSX. `bun run rust:test` runs all three suites; to run or update one:

| Suite                                                                 | Run                        | Update after an intended change |
| --------------------------------------------------------------------- | -------------------------- | ------------------------------- |
| Display-list snapshots (`core/crates/rentnerpdf/tests/snapshots/`)    | `bun run test:snapshots`   | `bun run test:snapshots:update` |
| Visual regression with hayro (`core/crates/rentnerpdf/tests/visual/`) | `bun run test:visual`      | `bun run test:visual:update`    |
| Determinism (repeated renders, engines, threads)                      | `bun run test:determinism` | –                               |

Every corpus engine registers the fonts in `fixtures/fonts/corpus.json` (Noto Sans first, then the script, emoji and variable fonts of the S6 typography documents `s6-*`). The text round trip (`cd core && cargo test --locked -p rentnerpdf --test typography`) extracts the text of every `s6-*` document from its PDF and compares it with the logical input; a new `s6-*` document is checked automatically.

The update commands set `RENTNERPDF_UPDATE_SNAPSHOTS=1` or `RENTNERPDF_UPDATE_BASELINES=1`; they rewrite only what changed and remove stale files. Review the snapshot diff and look at the new baseline PNGs before committing them. A failing visual run writes `actual`, `expected` and `diff` PNGs per page to `core/target/tmp/visual/<document>/`; CI uploads them as the `visual-diff-<os>` artifact. `cd core && cargo run --example render-documents -- <dir>` renders the corpus to PDF files for a look in real viewers.

For changes to the text pipeline (`core/crates/rentnerpdf/src/text`), also run the Parley differential oracle with `cd core/oracles/text && cargo run --locked`. It compares cluster mapping, glyphs, bidi levels and line breaks with `parley_engine` on `fixtures/text/corpus.json` and runs in CI as the `text oracle` job.

### Guides and playground

The TypeScript code blocks of `docs/usage.md` and `docs/migrating-from-react-pdf.md` are regions of the files in `web/src/tests/docs/` (`// #region name`, referenced by a `<!-- snippet: path#name -->` comment above the block). Edit the snippet file, then run `bun run docs:snippets` to copy it into the guide. `bun run typecheck` checks the snippet files; `bun run test` renders every snippet and fails when a guide drifts from them. React-PDF code in the migration notes is marked `<!-- not-checked: … -->`.

The playground (`web/playground`, [notes](../web/playground/README.md)) is a web app built with Bun's bundler. `bun run playground:dev` serves it on `http://127.0.0.1:4173`, rebuilds it when the app, the examples, `web/src` or the WebAssembly engine change and reloads open pages; `--file <path>` adds an app's document file to the preview. `bun run playground:build` writes a static build to `web/playground/dist` (git-ignored). Both need `bun run build:wasm` first. Its tests in `web/src/tests/playground` build it into a temporary directory. The `Playground` workflow runs it end to end in Chromium and Firefox; locally, `bun .github/scripts/ci/playground-e2e.ts --install-browsers` does the same. It is not deployed.

`bun run verify` runs the complete local suite, including the WASM build and packaging check. CI remains the source of required merge checks. If repository automation formats your changes, review its commit before merging. Long-running benchmarks and soak tests are reserved for release preparation or an explicit request.

## Pull requests

Use an English Conventional Commit title such as `fix: keep table headers on every page` or `feat: add running totals`. Explain the problem, resulting behavior, related issue, and checks performed. Call out compatibility changes and any checks you could not run. Keep unrelated refactors and dependency updates separate. Contributions are licensed under the repository's [MIT license](../LICENSE).
