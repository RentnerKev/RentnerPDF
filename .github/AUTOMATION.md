# Repository automation

## Checks and protected main

`main` requires the GitHub Actions checks `quality`, `rust`, `Analyze (javascript-typescript)`, `Analyze (rust)` and `Analyze (actions)`, an up-to-date branch, one approval, and resolved conversations. Stale approvals are dismissed. Force pushes and branch deletion are disabled. As with the sibling packages, repository administrators retain their normal bypass; automation uses ordinary protected-branch merges.

Repository auto-merge is enabled. Actions default to read-only permissions; only the trusted auto-merge job receives the narrowly scoped contents and pull-request write rights it needs. The repository allows Actions to approve pull requests, so verified Dependabot updates can satisfy the review rule.

CI has two required jobs:

- `rust` checks formatting, Clippy over all features (warnings denied via `CARGO_BUILD_WARNINGS`), tests including doctests, that `web/src/ir/ir.generated.ts` matches the Rust IR types, rustdoc (warnings denied) and the `wasm32-unknown-unknown` build of the WebAssembly binding with the toolchain pinned in `core/rust-toolchain.toml`.
- `quality` checks TypeScript types (package, type tests and automation), Oxlint, Bun and rustfmt formatting, builds the native Linux binding and the package, verifies that the committed napi-rs typings in `web/src/native/` match a fresh build, and runs the package tests, the automation tests in `.github/tests` and the packaging dry run.

The `benchmarks` job is not required. It builds RentnerPDF (pinned Rust toolchain, `bun run build`) for its adapter, installs the harness in `benchmarks/` with its own lockfile, typechecks it, renders every scenario with every adapter through the correctness gate, and smoke-runs the harness on Bun. Scenarios an adapter does not support yet (RentnerPDF S2) are reported as skipped tests and "not supported" in the report. Hosted runners are too noisy for comparable numbers (D-12), so it only proves the pipeline; it catches adapters broken by competitor updates or engine changes.

The `Platforms` workflow is the distribution proof. It runs on pull requests and main pushes that touch the engine, bindings, packaging or its scripts. It builds the 8 native targets (Linux glibc via the napi-rs cross toolchain with a glibc 2.17 floor, Linux musl via cargo-zigbuild, Windows and macOS on their own runners) and the WebAssembly package (wasm-bindgen with a pinned, checksum-verified binary). It assembles all npm packages with `npm publish --dry-run` and installs them from a local in-process registry with npm, pnpm, Yarn and Bun on real Linux (glibc and Alpine/musl), Windows and macOS runners for x64 and ARM64, then imports them with Node.js and Bun. It is not a required check because it is path-filtered.

The `Rendering` workflow checks the engine's output on Linux, Windows and macOS. It runs on pull requests and main pushes that touch `core/`, `fixtures/`, the bundled fonts or the workflow itself. Each `rendering <os>` job runs the display-list snapshots, the visual regression suite (pages rasterized with hayro and compared with the baseline PNGs; on failure the `visual-diff-<os>` artifact holds actual, expected and diff images) and the determinism tests, then renders the corpus with `examples/render-documents.rs` and uploads the PDFs. The `determinism across platforms` job compares their SHA-256 hashes; every platform must produce identical bytes. The workflow is not a required check because it is path-filtered; the required `rust` job runs the same suites on Linux as part of `cargo test --workspace`. Update commands for snapshots and baselines are in [CONTRIBUTING](CONTRIBUTING.md#rendering-output-corpus-snapshots-visual-and-determinism-suites).

CodeQL analyzes JavaScript/TypeScript, Rust and Actions. Gitleaks scans with redaction. Workflow Lint runs actionlint, zizmor (without SARIF upload), the full-SHA pin policy and shellcheck. Dependency audits run `bun audit` on the resolved Bun lockfiles (root and `benchmarks/`) and `cargo-deny` (advisories, licenses, bans, sources) on `core/Cargo.lock` on main pushes and daily.

## Dependabot policy

Dependabot checks Bun at `/` and `/benchmarks`, Cargo at `/core` and GitHub Actions daily at 03:00 Europe/Berlin. Each ecosystem has a one-day version-update cooldown. Minor/patch version updates are grouped; major updates stay separate. The `dependencies`, `bun`, `cargo`, `github-actions`, `major`, `minor`, `patch`, `security` and `ci` labels are provisioned. Dependabot alerts and automated security fixes are enabled; actual coverage depends on GitHub's ecosystem and dependency-graph support, while scheduled Bun and Cargo audits check the installed dependency graphs.

The metadata workflow runs trusted base automation. The privileged follow-up runs trusted main automation and verifies the successful run and attempt, workflow identity and unchanged definition, exact current PR head, bot identity, exclusively verified bot commits, and one digest-bearing minor/patch eligibility marker. It rechecks provenance before approving that exact commit and before enabling guarded squash auto-merge. The protected branch's required checks remain the merge gate. Major updates, human changes, forks and unverifiable metadata do not qualify.

Ordinary Dependabot auto-merge uses `GITHUB_TOKEN` and needs no personal token. GitHub's [Dependabot automation guide](https://docs.github.com/en/code-security/tutorials/secure-your-dependencies/automate-dependabot-with-actions) explains the relationship between automatic approval, auto-merge and required branch checks. The optional extra rebase workflow stays disabled. It can be enabled with repository variable `ENABLE_DEPENDABOT_REBASE=true` only after configuring the dedicated `DEPENDABOT_REBASE_TOKEN` secret: a fine-grained personal token limited to this repository with Contents read and Pull requests write. Do not reuse a broad token. The script rejects app identities and deduplicates rebase requests. Native Dependabot updating and ordinary auto-merge work independently of this optional workflow.

## npm releases

There is no release workflow yet, and `package.json` is marked `private` so an accidental `npm publish` fails. **No public npm or crates.io publication happens without the maintainer's explicit approval** (see [docs/planning/09-delivery.md](../docs/planning/09-delivery.md#publication-gate-maintainer-requirement-30112026)).

The release scripts in `.github/scripts/release` and their tests come from the sibling packages. They will be extended for the native platform packages (napi-rs) and the WASM package when Phase 0's distribution proof is ready. That release workflow will use npm Trusted Publishing (OIDC) with provenance, `npm publish` (not `bun publish`), a protected `npm-publish` environment with required maintainer approval, and publish platform packages before the main package.

## Community and supply-chain checks

Contribution, conduct, support, and private security-reporting guidance is linked from the README. GitHub Dependabot alerts, automated security updates, secret scanning with push protection, and private vulnerability reporting are enabled. CodeQL, redacted Gitleaks and guarded minor/patch Dependabot auto-merge are active.

The `autofix.ci` workflow formats maintained, tracked source, configuration, and documentation (Bun fmt) and Rust code (rustfmt) on pull requests and main pushes. It installs frozen dependencies without lifecycle scripts and uses a read-only workflow token. Applying fixes to pull requests requires the [autofix.ci GitHub App](https://autofix.ci/setup) to be installed for this repository; no personal access token is needed. Generated files, lockfiles, credentials, and build outputs are excluded, and the final patch is checked against the selected tracked-file list. The service does not accept changes under `.github`, so provider workflows, scripts, tests and community files there still require local formatting and the existing CI checks.

Dependency Review checks pull-request dependency changes and rejects newly introduced high or critical vulnerabilities reported by GitHub. Manual runs require explicit base and head refs. It posts no PR comments and does not execute repository code. GitHub's [dependency graph support](https://docs.github.com/en/code-security/reference/supply-chain-security/dependency-graph-supported-package-ecosystems) does not parse `bun.lock`; do not treat Dependency Review or Dependabot security alerts as complete transitive Bun coverage. The scheduled and main-push audits check resolved lockfile dependencies separately.

OpenSSF Scorecard runs on main pushes and weekly, publishes its security-practice assessment, and uploads SARIF findings to GitHub code scanning. Its isolated job runs only the approved pinned actions and uses short-lived GitHub credentials, with OIDC and security-event permissions limited to that job. The README badge links to the public assessment. A successful analysis is not a promise of a perfect score or proof that the package has no vulnerabilities.

## Release banner

RentnerPDF uses the [shared RentnerKev release banner](assets/release-banners/new-release-banner.png). The [release notes script](scripts/release/update-notes.ts) will upload it as `release-banner.png` and embed it in the release notes when the release workflow runs.
