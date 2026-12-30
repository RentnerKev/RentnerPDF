# Contributing to RentnerPDF

Thanks for helping improve @rentnerkev/pdf. Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## Before you start

Read the [README](../README.md), [usage guide](../docs/usage.md), [architecture](../docs/architecture.md) and [repository automation guide](AUTOMATION.md). Search [existing issues](https://github.com/RentnerKev/RentnerPDF/issues) before opening a bug report or feature request. For larger API, IR or architecture changes, discuss the proposal in an issue first.

Report vulnerabilities privately using the [security policy](../SECURITY.md), never in a public issue.

## Local development

Fork the repository and create a branch such as `fix/table-page-break` or `feat/running-totals`. You need:

- Bun as declared in `package.json` (currently 1.5.0).
- Rust via [rustup](https://rustup.rs). The toolchain, components and the `wasm32-unknown-unknown` target are pinned in `core/rust-toolchain.toml`; rustup installs them on first use inside `core/`.

```bash
bun install --frozen-lockfile
bun run build:native:debug
bun run test
```

The repository follows the hybrid layout: TypeScript under `web/src`, the Rust package under `core/`, and all project commands in the root `package.json`. Tests of the package live in `web/src/tests`, those of the project scripts in `scripts/tests` and those of the GitHub automation in `.github/tests`; each folder follows the paths of its sources. The apps and scripts that check the packaged library end to end live in `tests/e2e`, with their own tests in `tests/e2e/tests`.

Keep changes focused. Engine modules forbid `unsafe`, including the native worker pool, whose jobs own their data. Only the modules in `core/src/bindings` that call Node-API or the WebAssembly host contain unsafe operations. They offer safe functions to the other modules, and Clippy requires a `SAFETY` comment for every `unsafe` block. User input must never cause a panic. Add or update tests for changed behavior. Named TypeScript functions are declarations (`function name() {}`), and arrow functions are for callbacks; the linter checks it. Keep build output, native binaries and local credentials out of commits. The native module is loaded by the TypeScript loader in `web/src/native/loader.ts`. The in-tree Node-API binding's TypeScript declarations live in `web/src/native/binding.generated.d.ts`. The TypeScript IR types in `web/src/ir/ir.generated.ts` come from the Rust types in `core/src/ir.rs`; regenerate them with `bun run ir:generate`. Test inputs shared by Rust and TypeScript live in `fixtures/`. The bundled default font family lives in `web/src/fonts`; its files are unmodified upstream files whose URLs and SHA-256 hashes are recorded in `sources.json` and checked by the tests. Rust behavior tests live in `core/tests/`; unit tests of a private module are a child file of it (`#[cfg(test)] mod tests;`), not a block inside the source. Modules use `name.rs` with a `name/` folder, not `mod.rs`. The private `className` parser, cascade, color and theme algorithms in `core/src/style` have colocated tests in `src/style/tests/`. Pagination internals in `src/layout` have colocated scenario and property tests in `src/layout/tests/`; CI runs 64 random documents per property, and `PROPTEST_CASES=2000 cargo test --release --lib layout::tests::properties` (from `core/`) runs more locally. Tailwind's `theme.css` in `core/assets/theme/` is embedded unchanged; update it only by copying the file of a new Tailwind release.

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

### Test coverage

`bun run coverage` runs the Rust and TypeScript tests with instrumentation and prints how many statements of `core/src` and `web/src` they run. `coverage/summary.md` (git-ignored) lists the modules and the files with the largest gaps. `bun run coverage rust-tests report` measures only the Rust tests again, `bun run coverage package-tests report` only the package tests; the report takes the other lines from the last run. In CI, two jobs measure at the same time, and the `coverage` job writes the report to its job summary. It sets no threshold.

This needs builds of the WebAssembly engine and the package, [cargo-llvm-cov](https://github.com/taiki-e/cargo-llvm-cov) and the LLVM tools of the pinned toolchain:

```bash
cargo install cargo-llvm-cov --version 0.9.4 --locked
cd core && rustup component add llvm-tools && cd ..
bun run build:wasm && bun run build:ts
bun run coverage
```

A debug build of the engine (`build:wasm:debug`) works, too, but tests with a time limit can fail with it on a busy machine.

Neither LLVM nor Bun counts statements as such. The report counts executable lines, the closest unit both offer; `bun fmt` and rustfmt put almost every statement on its own line. Only the tests of `bun run rust:test` and `bun run test` count, not the browser checks in `tests/e2e/fixtures`. The Rust tests run in several processes with one thread each, because the threads of a process share the counters and slow each other down. The package tests run on an instrumented Node-API library, so the Rust numbers include the bindings (`core/src/bindings/napi`) and the Rust code that these tests reach through them. These lines are left out:

- **Test code:** items and modules behind `#[cfg(test)]` in `core/src`, and `web/src/tests`.
- **Build output:** the generated WebAssembly glue in `web/src/wasm/pkg`. The WASM tests run a second time on its source, `web/src/wasm/abi.ts`.
- **Type declarations** (`.d.ts`), which hold no code.
- **Rust code that this build does not compile:** code for `wasm32` only, and the generator of the IR types (feature `typescript`). The features are those of the `rust` job, `letterhead-redraw,viewer`.

Code that is hard to test stays in. TypeScript files that no test loads count as uncovered. So does code that runs only in a Web Worker, since Bun does not measure other threads.

### Rendering output: corpus, snapshots, visual and determinism suites

The documents in `web/src/tests/corpus` (written with the public JSX API, placeholder data only) are the output corpus. `bun run fixtures:generate` writes their IR to `fixtures/documents/<name>.json` and the image files a document uses to `<name>.assets.json` (images come from `fixtures/images` through `corpusImage()`), which the Rust suites read; `bun run test` fails when the committed files drift from the JSX. `bun run rust:test` runs all three suites; to run or update one:

| Suite                                               | Run                        | Update after an intended change |
| --------------------------------------------------- | -------------------------- | ------------------------------- |
| Display-list snapshots (`core/tests/snapshots/`)    | `bun run test:snapshots`   | `bun run test:snapshots:update` |
| Visual regression with hayro (`core/tests/visual/`) | `bun run test:visual`      | `bun run test:visual:update`    |
| Determinism (repeated renders, engines, threads)    | `bun run test:determinism` | –                               |

Every corpus engine registers the fonts in `fixtures/fonts/corpus.json` (Noto Sans first, then the script, emoji and variable fonts of the S6 typography documents `s6-*`). The text round trip (`cd core && cargo test --locked --test typography`) extracts the text of every `s6-*` document from its PDF and compares it with the logical input; a new `s6-*` document is checked automatically.

The update commands set `RENTNERPDF_UPDATE_SNAPSHOTS=1` or `RENTNERPDF_UPDATE_BASELINES=1`; they rewrite only what changed and remove stale files. Review the snapshot diff and look at the new baseline PNGs before committing them. A failing visual run writes `actual`, `expected` and `diff` PNGs per page to `core/target/tmp/visual/<document>/`; CI uploads them as the `visual-diff-<os>` artifact. `cd core && cargo run --example render-documents -- <dir>` renders the corpus to PDF files for a look in real viewers.

For changes to the text pipeline (`core/src/text`), also run the Parley differential oracle with `cd tools/text-oracle && cargo run --locked`. It compares cluster mapping, glyphs, bidi levels and line breaks with `parley_engine` on `fixtures/text/corpus.json` and runs in CI as the `text oracle` job.

### Guides and playground

The TypeScript code blocks of the README, the usage and migration guides and the recipes (`snippetDocuments` in `scripts/docs/snippets.ts`) are regions of the files in `web/src/tests/docs/` or `examples/` (`// #region name`, referenced by a `<!-- snippet: path#name -->` comment above the block). Edit the snippet file, then run `bun run docs:snippets` to copy it into the guide. `bun run typecheck` checks the snippet files; `bun run test` renders the snippets that run without a server or Wrangler and fails when a guide drifts from them. React-PDF code in the migration notes is marked `<!-- not-checked: … -->`.

The playground (`web/playground`, [notes](../web/playground/README.md)) is a web app built with Bun's bundler. `bun run playground:dev` serves it on `http://127.0.0.1:4173`, rebuilds it when the app, the examples, `web/src` or the WebAssembly engine change and reloads open pages; `--file <path>` adds an app's document file to the preview. `bun run playground:build` writes a static build to `web/playground/dist` (git-ignored). Both need `bun run build:wasm` first. Its tests live in `web/playground/src/tests`; the ones in `scripts/tests/playground` build it into a temporary directory. The `Playground` workflow runs it end to end in Chromium and Firefox; locally, `bun tests/e2e/scripts/playground-e2e.ts --install-browsers` does the same. It is not deployed.

`bun run verify` runs the complete local suite, including the WASM build and packaging check. CI remains the source of required merge checks. If repository automation formats your changes, review its commit before merging. Long-running benchmarks and soak tests are reserved for release preparation or an explicit request.

## Pull requests

Use an English Conventional Commit title such as `fix: keep table headers on every page` or `feat: add running totals`. Explain the problem, resulting behavior, related issue, and checks performed. Call out compatibility changes and any checks you could not run. Keep unrelated refactors and dependency updates separate. Contributions are licensed under the repository's [MIT license](../LICENSE).

## Review

Every change reaches `main` through a pull request. The [maintainer](GOVERNANCE.md#roles) reviews it on GitHub and checks that:

- the change solves the described problem and stays within its scope,
- tests cover the new behavior, and a bug fix has a test that fails without it,
- public APIs, the IR and the rendered output stay compatible, or the pull request names the break,
- untrusted input is validated and limited before it is used, and cannot cause a panic or an unbounded loop,
- new `unsafe` code stays inside the binding modules that allow it and explains in a `SAFETY` comment why it is sound,
- no third-party runtime dependency, credential or personal data is added,
- workflow changes keep minimal permissions and never run pull request code with write access,
- the guides and the changelog match the new behavior,
- the [security model](../docs/security-model.md) is updated when a change adds an entry point for untrusted input.

A change is accepted when the required checks pass, all conversations are resolved and the maintainer approves it. The project has one maintainer, so nobody else approves the maintainer's own pull requests. They must meet the same list and pass the same checks.
