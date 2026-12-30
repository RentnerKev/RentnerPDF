# Repository automation

## Checks and protected main

`main` requires the GitHub Actions checks `quality`, `rust`, `Analyze (javascript-typescript)`, `Analyze (rust)` and `Analyze (actions)`, an up-to-date branch, one approval, and resolved conversations. Stale approvals are dismissed. Force pushes and branch deletion are disabled. As with the sibling packages, repository administrators retain their normal bypass; automation uses ordinary protected-branch merges.

Repository auto-merge is enabled. Actions default to read-only permissions; only the trusted auto-merge job receives the narrowly scoped contents and pull-request write rights it needs. The repository allows Actions to approve pull requests, so verified Dependabot updates can satisfy the review rule.

CI has two required jobs:

- `rust` runs Clippy over all features (warnings denied via `CARGO_BUILD_WARNINGS`), tests including doctests, and rustdoc with warnings denied. It checks that `web/src/ir/ir.generated.ts` matches the Rust IR types and that changes to the product Cargo manifest or lockfile are reflected in the dependent workspaces. It uses the toolchain pinned in `core/rust-toolchain.toml`.
- `quality` checks TypeScript types (package, type tests and automation), `bun lint` with type information (see below), Bun and rustfmt formatting, builds the native Linux binding and the package, verifies that the committed typings in `web/src/native/` match a fresh build, builds the WebAssembly engine (`bun run build:wasm`), checks the standalone viewer (`bun run test:viewer`), and runs the package tests (including the WebAssembly backend under Bun and Node.js), the automation tests in `.github/tests` and `tests/e2e/tests` and the packaging dry run.

The required `quality` job and the npm release gate reject normal and build dependencies for every native target, the WASM engine, the standalone WASM viewer, the WASM invoice reader and the full feature set. Run `bun --no-env-file .github/scripts/ci/production-dependencies.ts` locally. The check also rejects runtime dependencies and required peers in the private root `package.json`.

The `coverage` job is not required. It writes the statement coverage of `core/src` and `web/src` to its job summary, with the modules and files that have the largest gaps. The numbers come from two jobs that run at the same time, `coverage (rust-tests)` and `coverage (package-tests)`; they pass the counted lines on as artifacts for one day. The job sets no threshold and fails only when a test or a measurement fails. The report then names the measurement that is missing. [CONTRIBUTING](CONTRIBUTING.md#test-coverage) explains what counts. `cargo-llvm-cov` is installed from its release archive with a pinned SHA-256; Dependabot does not update it.

The `text oracle` job runs the locked workspace in `tools/text-oracle` and compares cluster mapping, glyphs and line breaks with `parley_engine` on the text corpus.

The `react <version>` jobs are not required. They check the React path (`@rentnerkev/pdf/react`) against React 19.0.0 (the oldest supported release), the `latest` release and the `canary` channel: each installs that version as a dev dependency (canary builds are exempt from the one-day minimum release age), builds the package, runs `web/src/tests/react` with React's development and production builds, and renders through the built package on Node.js (`tests/e2e/scripts/react-smoke.ts`). A failing canary job is an early warning that React changed its server markup. It does not block a pull request, but the npm release needs a CI run that passed completely.

The `benchmarks` job is not required. It builds RentnerPDF (pinned Rust toolchain, `bun run build`) for its adapter, installs the harness in `benchmarks/` with its own lockfile, typechecks and tests it, renders every document scenario except S11 with every adapter through the correctness gate (the WebAssembly adapter is skipped, since the job does not build that engine), and smoke-runs the orchestrator on Bun with S2 and the load scenarios S8, S9 and S13 for pdfmake and RentnerPDF. Scenarios an adapter does not support are reported as skipped tests and "not supported" in the report. Hosted runners are too noisy for comparable numbers here, so it only proves the pipeline; it catches adapters broken by competitor updates or engine changes.

The `Performance` workflow enforces the performance budgets documented in the [benchmark harness](../benchmarks/README.md#performance-budgets). Its `budgets <os>` jobs build RentnerPDF (and on Linux the WebAssembly engine), run `bun run bench:budgets` (three harness repeats on Node.js 24, medians against `benchmarks/budgets.json`), write the table to the job summary and upload the measurements as `budgets-<os>-attempt-<n>`. Budgets come in two tiers (`tier` in `budgets.json`): pull requests and main pushes that touch `core/`, `web/src/`, `scripts/`, `benchmarks/`, the manifests or the workflow run `budgets ubuntu-latest` with the `pull-request` budgets (binary sizes, the S2 invoice's peak RSS and render heap; about the wall time of the CI jobs it runs beside); the weekly run (Monday 03:41 UTC) and `workflow_dispatch` run every budget on `ubuntu-latest` and `windows-latest`. The concurrency group includes the event, so a main push never cancels the weekly run. A budget that fails, or that `budgets.json` loosens against the base branch (from the merge commit's first parent), fails the job unless a maintainer accepts it: the `performance-regression-accepted` label plus one `Performance-Regression-Accepted: <budget>: <justification>` line per budget in the PR body. `.github/scripts/ci/performance-acceptance.ts` reads label and body from the event payload as data; the workflow re-runs on `edited` and `unlabeled`, so add the label first and the line second: the body edit re-evaluates the check, and removing the label withdraws the acceptance. It does not run on `labeled`, because every label would start a run of its own and OpenSSF Scorecard reads only the first 30 check suites of a commit to find CodeQL. Moving a budget out of the pull-request tier counts as loosening it. The check runs the pull request's own code, so changes to it or to `budgets.json` are reviewed like code. A maintainer can make `budgets ubuntu-latest` a required check in the repository settings.

The `Benchmark report` workflow runs weekly (Monday 03:17 UTC), on demand and when a maintainer adds the `benchmark-report` label to a pull request. It measures the unreleased candidate at the commit GitHub records as the run's head. Release notes verify that commit and require a successful run from this repository's own branches. The baseline is the latest published stable release below the candidate version. The workflow builds the native and WebAssembly engines of both revisions and measures each scenario group on one four-vCPU GitHub-hosted Linux runner with qpdf for correctness checks, alternating the release order between scenarios. Before that, each job warms the runner up, and the native S8 batch and S13 server are repeated in [alternating rounds](../benchmarks/README.md#published-report). pdfmake and React-PDF measure the README focus scenarios on the same runners. The `viewer` job measures the PDF viewers of the candidate, and the live preview of both revisions in turns on one runner. Release notes accept such a same-run archive only when its baseline is the predecessor tag. The `publish` job uploads `README.md`, `docs/benchmarks.md` and `docs/benchmark-results.json` as `benchmark-report`. Download them with `gh run download <run-id> --name benchmark-report --dir .` from the repository root, review the results and commit the files in the release pull request. [Published benchmark policy](../benchmarks/README.md#published-report)

The `Platforms` workflow builds the six native targets and WebAssembly. It verifies the SDK tarball, the six platform tarballs and the public export map, then runs `npm publish --dry-run` on each. The protected publish job checks registry versions and digests before writing. Consumers install `@rentnerkev/pdf` from the local registry with npm, pnpm, Yarn and Bun. The Linux and Windows x64 and ARM64 checks verify the matching native package and render PDFs; they also export and merge pages with render progress and compare the bytes with WebAssembly, which the WebAssembly checks repeat through the worker protocol. The Alpine jobs use Node.js and musl Bun. Linux x64 also checks Deno's native resolver condition, WebAssembly with optional dependencies omitted or only foreign platforms available, and an isolated pnpm consumer bundled with esbuild.

The `framework <target>` jobs build Nitro's `node-server` and `bun` presets from the staged packages. They check that each isolated output carries the selected platform package, fonts and WebAssembly, render with both engines and check `vite dev` and the client guard. On Linux x64, the job then builds the TanStack Start example (`examples/tanstack-start`) with the same packages and the `node-server` preset, type-checks it and runs the fixture's Playwright tests against its output in Chromium and Firefox: the viewer with an existing PDF, and the live preview with pages from a server route and from the WebAssembly engine in a Web Worker. Traces of failed tests are uploaded as `framework-results-<attempt>`. Run `bun run pack:framework` locally after `bun run pack:packages`, add `--example` for the example's tests with the Playwright browsers installed on the machine (`--install-browsers` downloads them), or pass `--project <dir>` to test an existing Bun project.

The `browser preview` job on Linux x64 installs the Vite preview fixture (`tests/e2e/fixtures/vite-preview`: Vite, React and Playwright from its committed lockfile) and adds the tested tarball from the local registry. It type-checks the fixture and checks that the Vite plugin fails client builds whose pages call `renderToPdf()` from the React entry or `createEngine()` from the root, or import `@rentnerkev/pdf/node`. The production build with `usePdf()`, `<PdfPreview>` and `createWorkerEngine()` must pass, with the engine only in the render worker's chunk. Playwright then runs the fixture's tests in Chromium and Firefox against `vite preview`, without cross-origin isolation headers: the WebAssembly engine in a module worker (page export and merging, byte for byte as the native engine of the Playwright process, and render progress), cancellation on the page and in the worker's queue, `close()`, failing workers and asset URLs, and the React preview (debouncing, a newer draft cancelling the render, failures, a hidden and revealed `Activity`, unmounting). Traces of failed tests are uploaded as `browser-results-<attempt>`. Run `bun run pack:browser` locally after `bun run pack:packages`; it uses the Playwright browsers installed on the machine (`--install-browsers` downloads them).

The `nextjs` job on Linux x64 builds the Next.js fixture from the staged packages. It runs the standalone server away from the project and renders both routes on the native and WebAssembly engines. It checks the client output, the host's traced platform package, fonts and WASM, and reports their size. Then it builds the example for React developers (`examples/nextjs`) with the same packages and runs the fixture's Playwright tests against `next start` in Chromium and Firefox: the viewer with an existing PDF, and the live preview with pages from the server and from the WebAssembly engine in a Web Worker. Traces of failed tests are uploaded as `nextjs-results-<attempt>`. Run `bun run pack:nextjs` locally after `bun run pack:packages`; it uses the Playwright browsers installed on the machine (`--install-browsers` downloads them).

The `cloudflare workers` job on Linux x64 installs the Cloudflare Workers fixture (`tests/e2e/fixtures/cloudflare-workers`: Wrangler from its committed lockfile) and adds the tested tarball from the local registry. It type-checks the fixture and bundles it with `wrangler deploy --dry-run`: Wrangler resolves the package's `workerd` entry, which carries the WebAssembly engine and the invoice reader as compiled modules, and the fonts the Worker imports as Data modules. The job checks those modules, prints the upload's size compressed with gzip and fails above the Workers Paid limit of 10 MB. Then `wrangler dev` runs the Worker in local workerd: the invoice renders two pages on the WebAssembly engine, and `createEngine()` without fonts fails with the explanation. Run `bun run pack:workerd` locally after `bun run pack:packages`. Platforms is path-filtered.

The `Repeatable builds` workflow builds the artifacts of every release target twice on one runner and compares their SHA-256 hashes: the native addon or the WebAssembly modules, the TypeScript output and the npm tarball (`.github/scripts/ci/repeatable-build.ts`). The first build uses the release environment. The second has another checkout path, Cargo home and target folder, and empty caches. The job summary lists both hashes of each artifact. If they differ, the job fails and uploads both packages as `repeatable-<target>-attempt-<n>`. The workflow runs weekly, on demand and on pull requests that change the toolchain, the lockfiles, the build scripts or the packaging. It is path-filtered and not required. [Repeat a release build](#repeat-a-release-build)

The `Playground` workflow runs the developer playground (`web/playground`) end to end on pull requests and main pushes that touch the engine, `web/src`, the playground, its scripts, the manifests, its fixture or the workflow. The `playground` job on Linux x64 builds the WebAssembly engine (release recipe) and runs `tests/e2e/scripts/playground-e2e.ts`: it builds the playground, serves the static build with a plain file server below `/RentnerPDF/`, starts `bun run playground:dev` with the app file of `tests/e2e/fixtures/playground/app`, installs the fixture (Playwright from its committed lockfile) and type-checks it. The fixture's Playwright tests then run in Chromium and Firefox: the static build renders, and syntax errors, engine errors, thrown errors and warnings name the editor's lines and move the cursor there; completion adds imports; the development server previews the app file, renders again after changes on disk without a reload and locates warnings and build errors in the app's files. On failure the `playground-results-<attempt>` artifact holds the traces. It is not a required check because it is path-filtered.

The `Rendering` workflow checks the engine's output on Linux and Windows; macOS has no CI jobs and is served by the WebAssembly backend, which the WASM parity test in `quality` compares byte for byte with the native one. It runs on pull requests and main pushes that touch `core/`, `fixtures/`, the bundled fonts or the workflow itself. On Windows and on manual runs, the rendering job runs the display-list snapshots, the visual regression suite (pages rasterized with hayro and compared with the baseline PNGs; on failure the `visual-diff-<os>` artifact holds actual, expected and diff images) and the determinism tests, and uploads any differences. Both platforms render the corpus with `examples/render-documents.rs` and upload the PDFs. The `determinism across platforms` job compares their SHA-256 hashes; every platform must produce identical bytes. The workflow is not a required check because it is path-filtered; the required `rust` job runs the same suites on Linux as part of `cargo test --locked --features letterhead-redraw,viewer`. Update commands for snapshots and baselines are in [CONTRIBUTING](CONTRIBUTING.md#rendering-output-corpus-snapshots-visual-and-determinism-suites).

The `Standards` workflow runs on Linux for changes to the engine, TypeScript sources, fixtures, validators and workflow files. It builds the native binding and checks the supported PDF/A levels and PDF/UA-1 with veraPDF. Mustang checks the ZUGFeRD recipe on stationery and generated Factur-X PDFs. KoSIT checks generated XRechnung CII and UBL documents against the XRechnung configuration. `scripts/standards/invoice-validation.ts` compares `validateXmlInvoice()` with KoSIT on the invoice corpus: XRechnung with that configuration, the other profiles with the CEN validation artefacts 1.3.17. `scripts/standards/tools.ts` pins the validators, the configuration and the artefacts with SHA-256 checksums. The workflow uses Temurin 25 and uploads the rendered documents and reports on failure. With Java installed, run `bun scripts/validate-pdf.ts --install`, `bun scripts/validate-pdf.ts --all --zugferd` and `bun scripts/validate-pdf.ts --e-invoices` locally.

The `Fuzz` workflow runs the thirteen cargo-fuzz targets in `tools/fuzz`: React markup, IR JSON, SVG, raster image, letterhead PDF import and redraw, font, theme CSS, columnar channel and document fields, each followed by a render with tight limits, the PDF viewer, the page export with merging and password protection, and the reader of invoice XML. On affected pull requests and main pushes, each target runs for 60 seconds on a pinned nightly toolchain. The job checks the workspace with `cargo metadata --locked` before fuzzing and verifies that `Cargo.lock` is unchanged afterward. A manual run accepts a `minutes` input from 1 to 300 per target and uploads each corpus as `fuzz-corpus-<target>`. A crashing input is uploaded as `fuzz-<target>`. Fuzz is path-filtered. The required `rust` job runs the markup decoder's stable property tests.

CodeQL analyzes JavaScript/TypeScript, Rust and Actions. Gitleaks scans with redaction. Workflow Lint runs actionlint, zizmor (without SARIF upload), the full-SHA pin policy and shellcheck. On main pushes, daily, and on pull requests that change a Bun or Cargo manifest or lockfile, `core/deny.toml` or the workflow, Dependency Audit runs `bun audit` on the root, benchmark, TanStack Start, Vite preview, playground, Next.js, Cloudflare Workers, Next.js example and TanStack Start example lockfiles. It uses `core/deny.toml` to check advisories, licenses, bans and sources in the locked product and text oracle workspaces. The fuzz workspace runs advisories, bans and sources against the same policy. Its test-only `libfuzzer-sys` dependency requires NCSA, which the product license policy does not allow.

Every RustSec advisory fails cargo-deny, including unmaintained, unsound and yanked transitive crates (`unmaintained = "all"`, `yanked = "deny"`). The engine parses untrusted fonts, images and SVG, and an unmaintained parser on that path no longer gets fixes, so it needs a decision even when only an upstream release can remove it. A finding is accepted only as a reviewed `ignore` entry in `core/deny.toml` with the advisory ID or `crate@version`, the reason and the condition for removing it. The npm release runs the same workflow as a gate (`release: true`): the root Bun lockfile and the product Cargo workspace must pass. The benchmark harness, the fixtures, the examples and the oracle and fuzz workspaces are neither shipped nor used to build the package; their findings stay maintenance work for the daily run and do not block a release.

`bun lint` checks the package, Playground, scripts, automation and benchmark sources with type information from Bun's built-in type checker; `bun run typecheck` stays the type checker. `web/src/tests`, `scripts` and `web/playground` have a `tsconfig.json` that extends the project they are checked with, so the linter sees their compiler options. The fixtures and the examples have their own dependencies, which the `quality` job does not install, and get the rules without type information (`--no-type-aware`). The `[lint]` section of `bunfig.toml` keeps the rules oxlint ran before: rules that only report deliberate patterns here, and Bun's default rules the project has not adopted yet, are off with the reason next to them. Inline exceptions use `eslint-disable` comments with a reason.

## Dependabot policy

Dependabot checks Bun at `/`, `/benchmarks`, `/tests/e2e/fixtures/tanstack-start`, `/tests/e2e/fixtures/vite-preview`, `/tests/e2e/fixtures/playground`, `/tests/e2e/fixtures/nextjs`, `/tests/e2e/fixtures/cloudflare-workers`, `/examples/nextjs` and `/examples/tanstack-start`, Cargo at `/core` and GitHub Actions daily at 03:00 Europe/Berlin. Each ecosystem has a one-day version-update cooldown. Minor/patch version updates are grouped; major updates stay separate. The `dependencies`, `bun`, `cargo`, `github-actions`, `major`, `minor`, `patch`, `security` and `ci` labels are provisioned, as are `performance-regression-accepted` and `benchmark-report` for the performance workflows. Dependabot alerts and automated security fixes are enabled; actual coverage depends on GitHub's ecosystem and dependency-graph support, while scheduled Bun and Cargo audits check the installed dependency graphs.

The fuzz and text-oracle Cargo workspaces depend on `rentnerpdf` by path and keep their own lockfiles. The `autofix.ci` workflow verifies the current same-repository Dependabot Cargo head, its signed bot commits and its product manifest and lockfile changes using automation from the base branch. Cargo resolves both dependent lockfiles against their own manifest constraints and replays compatible registry versions changed by the update. All three manifests must pass `cargo metadata --locked`. The installed autofix.ci app commits any resulting changes to `tools/fuzz/Cargo.lock` and `tools/text-oracle/Cargo.lock`, and GitHub runs the PR checks on the new head. The required `rust` job blocks a Cargo update while either lockfile needs synchronization. A head with an autofix commit requires maintainer review under the bot-only approval policy below.

The metadata workflow runs trusted base automation. The privileged follow-up runs trusted main automation and verifies the successful run and attempt, workflow identity and unchanged definition, exact current PR head, bot identity, exclusively verified bot commits, and one digest-bearing minor/patch eligibility marker. It rechecks provenance before approving that exact commit and before enabling guarded squash auto-merge. The protected branch's required checks remain the merge gate. Major updates, human changes, forks and unverifiable metadata do not qualify. Neither does an update of a third-party action (not owned by `actions` or `github`) that runs in a privileged workflow: one that grants a write permission, uses a deployment environment or a secret beyond the workflow token, runs on `pull_request_target` or `workflow_run`, or is a reusable workflow that such a workflow calls. `classify-update.ts` derives these actions from the workflows of the trusted base checkout, so a maintainer reviews, for example, `oven-sh/setup-bun`, the Platforms build tools and `ossf/scorecard-action` updates; other minor and patch updates keep the automatic path.

Ordinary Dependabot auto-merge uses `GITHUB_TOKEN` and needs no personal token. GitHub's [Dependabot automation guide](https://docs.github.com/en/code-security/tutorials/secure-your-dependencies/automate-dependabot-with-actions) explains the relationship between automatic approval, auto-merge and required branch checks.

## Pull request labels

The `PR Labels` workflow labels every pull request against `main`, including those from forks:

| Source           | Labels                                                                                                                                       |
| ---------------- | -------------------------------------------------------------------------------------------------------------------------------------------- |
| Title type       | `feat` → `enhancement`, `fix` → `bug`, `docs` → `documentation`, `perf` → `performance`, `refactor` → `refactoring`, `deps` → `dependencies` |
| `!` in the title | `breaking-change`                                                                                                                            |
| Changed paths    | `area: core`, `area: web`, `area: viewer`, `area: playground`, `area: benchmarks`, `ci` (rules in [labeler.yml](labeler.yml))                |

A title edit replaces the labels that the workflow added for the old title. The workflow removes no other labels. It adds a missing label again on the next push, so correct the title instead of removing a type label. `security`, `benchmark-report` and `performance-regression-accepted` stay manual. Create a label in the repository before a rule uses it.

The workflow starts when the `PR Title` run of the pull request completes, whatever its result. The token of a fork pull request cannot write labels, and GitHub [blocks `pull_request_target`](https://docs.github.com/en/actions/reference/security/securely-using-pull_request_target#default-policy-for-pull_request_target) in public repositories by default. A pull request with merge conflicts starts no `PR Title` run, so it gets its labels after the conflicts are resolved. The job checks out `main`, reads the title and the changed paths as data, and never checks out or runs pull-request code.

## npm releases

The [npm release workflow](workflows/npm-publish.yml) runs when `RentnerKev` publishes a stable GitHub release. The tag must match the committed package version and resolve to the event commit on `main`. Platforms assembles seven same-version packages from the private source manifest and records the index and tarball digests. The protected job downloads the exact artifact by ID after the consumer and framework jobs, the dependency audit gate and the workflow check pass.

The workflow check runs beside the platform builds, before the environment asks for approval (`.github/scripts/release/workflow-runs.ts`). It requires a successful `CI`, `Rendering` and `Standards` run for the release commit:

- Runs count when they come from this repository and tested the release commit: pushes to `main`, and manual runs on `main` or on the release tag. Runs of pull requests, forks and other branches do not count. The latest attempt of each workflow decides, and the whole run must succeed, including jobs that pull requests do not require, such as `coverage` and `react canary`.
- The check waits up to 45 minutes for workflows that are still running. It stops the release at once when one failed or was cancelled, and after two minutes when one has no run. The message names each workflow with its state and link.
- The protected job repeats the check after the approval and on every retry, before it writes to npm. A workflow that failed in the meantime stops the publication, also when some of the seven packages are already on npm.
- `Rendering` and `Standards` start only when certain files change, and a newer push to `main` cancels older runs. Start a missing or cancelled workflow on the release tag. This tests the tagged commit even when `main` has moved on, and later pushes do not cancel it:

    ```sh
    gh workflow run rendering.yml --repo RentnerKev/RentnerPDF --ref v1.4.0
    ```

- When all three have passed, re-run the failed jobs of the release run. If the commit itself is at fault, fix it on `main` and publish a new version.

Configure `npm-publish` as a protected GitHub environment with a required reviewer and deployment restricted to release tags (`v*`). If GitHub's **Prevent self-review** option is enabled, assign a separate reviewer who can approve the maintainer's deployments. Publish each release from a tested `main` commit. Obtain explicit maintainer approval for every npm publication, Trusted Publisher setup, and dist-tag change. This distribution uses npm and keeps the package and Rust engines on the same release version.

Configure the npm Trusted Publisher on all seven packages with owner `RentnerKev`, repository `RentnerPDF`, workflow `npm-publish.yml`, environment `npm-publish`, and permission to publish directly. A maintainer must first create each new public package with 2FA. Publish the separate bootstrap version `0.0.1` with `--tag bootstrap` so the first release version stays available for the workflow. Complete the first successful OIDC publish within two days of setting up each new connection. Then require 2FA and disallow token-based publishing. [npm Trusted Publishing](https://docs.npmjs.com/trusted-publishers/)

After the environment review, the OIDC job checks all seven package names and publisher connections. It publishes the platform packages first and verifies their public tarball bytes, release provenance and `latest` tag before publishing `@rentnerkev/pdf`. On retry, verified versions are skipped. Retry failed jobs in the same release run to reuse the tested tarballs. Each release run has its own concurrency group; only the publish jobs share one, so `latest` moves one release at a time. GitHub keeps one waiting job per group and cancels it when another joins, so while a publication runs, let at most one later release wait for it. The final jobs install from npm and render on Linux and Windows.

Use the secret-free Platforms workflow for a dry run. Release builds skip Cargo, Zig and Bun caches. The publication job uses Node.js 26 and npm CLI 12.2.3.

## Community and supply-chain checks

Contribution, conduct, support, and private security-reporting guidance is linked from the README. GitHub Dependabot alerts, automated security updates, secret scanning with push protection, and private vulnerability reporting are enabled. CodeQL, redacted Gitleaks and guarded minor/patch Dependabot auto-merge are active.

The `autofix.ci` workflow formats maintained, tracked source, configuration, and documentation (Bun fmt) and Rust code (rustfmt) on pull requests and main pushes. It uses the pinned toolchains and a read-only workflow token. The installed [autofix.ci GitHub App](https://autofix.ci/setup) applies fixes to pull requests. Formatting excludes generated files, lockfiles, credentials, and build outputs, and the final patch is checked against the selected tracked-file list. The service does not accept changes under `.github`, so provider workflows, scripts, tests and community files there still require local formatting and the existing CI checks.

Dependency Review checks pull-request dependency changes and rejects newly introduced high or critical vulnerabilities reported by GitHub. Manual runs require explicit base and head refs. It posts no PR comments and does not execute repository code. GitHub's [dependency graph support](https://docs.github.com/en/code-security/reference/supply-chain-security/dependency-graph-supported-package-ecosystems) does not parse `bun.lock`; do not treat Dependency Review or Dependabot security alerts as complete transitive Bun coverage. The scheduled and main-push audits check resolved lockfile dependencies separately.

The [Socket Security GitHub App](https://github.com/apps/socket-security) checks dependency changes in pull requests for supply-chain risks and comments on them. [socket.yml](../socket.yml) enables it for every pull request; its alert policy is set in the Socket dashboard.

The [CodeRabbit GitHub App](https://github.com/apps/coderabbitai) reviews a pull request only on request, with the settings in [.coderabbit.yaml](../.coderabbit.yaml). Comment `@coderabbitai review` to review the new commits or `@coderabbitai full review` to review everything; the comment must contain nothing else. CodeRabbit has no setting that limits these commands to the maintainer of a personal repository. It does not approve pull requests, set labels or edit descriptions. `main` requires resolved conversations, so resolve its threads before merging and do not request a review on Dependabot pull requests, where an open thread would stop the auto-merge. Neither app is a required check.

OpenSSF Scorecard runs on main pushes and weekly, publishes its security-practice assessment, and uploads SARIF findings to GitHub code scanning. Its isolated job runs only the approved pinned actions and uses short-lived GitHub credentials, with OIDC and security-event permissions limited to that job. The README badge links to the public assessment. A successful analysis is not a promise of a perfect score or proof that the package has no vulnerabilities.

## Security findings

These deadlines apply to findings in code or dependencies that are part of a published package. They count from the day the finding is reported.

| Severity         | Deadline                             |
| ---------------- | ------------------------------------ |
| Critical or high | Fixed before the next release        |
| Medium           | Fixed within 90 days                 |
| Low              | Handled with the regular maintenance |

- **Code scanning:** CodeQL runs on every pull request, on `main` and weekly. A finding may be dismissed only as a false positive, as test-only code or as not exploitable, with a comment that explains why.
- **Dependencies:** every RustSec advisory and every license outside the allowlist fails the dependency audit, and the npm release cannot start until it passes. An exception needs a reviewed entry in `core/deny.toml` with the reason and the condition for removing it.
- **Fuzzing:** a crash or a hang in a shipped parser counts as high. The fix adds the input as a regression test.
- **Secrets:** a leaked credential is revoked immediately, as described in [Credentials](#credentials).

Findings in tests, benchmarks, fixtures and development tools do not block a release. They are fixed with the regular maintenance.

## Credentials

Workflows use only short-lived credentials: the `GITHUB_TOKEN` of the run and, for publishing, an OIDC token from the protected `npm-publish` environment. The publish script stops if it finds an npm token.

- **Storing:** credentials never belong in the repository, issues, logs or artifacts. Secret scanning with push protection and Gitleaks check for them. If a service offers no short-lived credentials, store its secret in a protected GitHub environment, with the smallest scope and an expiry date.
- **Access:** only the people listed in [Governance](GOVERNANCE.md#access-to-sensitive-resources) manage credentials. Their GitHub and npm accounts use two-factor authentication. Workflows that run pull request code never receive a secret or a write token.
- **Rotating:** replace a stored secret at least once a year, and immediately when a person with access leaves or the secret may have leaked. Revoke and delete a secret as soon as no workflow needs it. After a leak, revoke it first, then check the logs of the affected service and the published packages.

## GitHub release notes

Run `Prepare GitHub release notes` from the intended release revision after committing the benchmark report, raw results and README table. The workflow checks the current version and its immediate published predecessor and writes the title, notes and banner to the `release-notes` Actions artifact. A pull request that changes the release notes inputs always runs the script's tests, but renders the notes only when its version has no tag yet, such as a release pull request. The notes use the highlights from the versioned changelog, the paired benchmark summary, install and update commands, the tagged README and the contributors verified from GitHub. [Changelog](../CHANGELOG.md) · [Release style example](https://github.com/RentnerKev/RentnerPDF/releases/tag/v1.1.0)

Use `release-title.txt` and `release-notes.md` when creating the GitHub release. Attach `release-banner.png` before publishing. The GitHub release publication triggers the protected npm workflow.

## Verify release signatures

The npm workflow uses Trusted Publishing with Sigstore provenance for all seven packages. After the npm consumer smoke tests, it verifies the seven bundles against the exact tested tarballs, release tag, source commit and publishing workflow. It attaches the bundles as `npm-provenance.intoto.jsonl` to the GitHub Release. OpenSSF Scorecard reads SLSA provenance files attached to releases. [npm provenance](https://docs.npmjs.com/trusted-publishers/#automatic-provenance-generation) · [OpenSSF Signed-Releases](https://github.com/ossf/scorecard/blob/main/docs/checks.md#signed-releases)

To verify a published package, select its version and run these commands with npm and the GitHub CLI. Use the same version of an optional native package to verify that package.

```sh
version=1.4.0
repo=RentnerKev/RentnerPDF
gh release download "v$version" --repo "$repo" --pattern 'npm-provenance.intoto.jsonl'
tarball=$(npm pack "@rentnerkev/pdf@$version" --ignore-scripts --silent)
commit=$(gh api "repos/$repo/commits/v$version" --jq .sha)
gh attestation verify "$tarball" \
    --bundle npm-provenance.intoto.jsonl --digest-alg sha512 \
    --repo "$repo" --signer-workflow "$repo/.github/workflows/npm-publish.yml" \
    --source-ref "refs/tags/v$version" --source-digest "$commit" --deny-self-hosted-runners
```

GitHub also attests releases published with release immutability enabled. Use `gh release verify` to verify the tag, source commit and GitHub assets of an immutable release. [GitHub immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)

## Repeat a release build

With the same tools, a second build of a release tag gives the same bytes as the published packages. Anyone can check that a package comes from the tagged source:

| Artifact                                 | Same SHA-256 hash                                        | What must match                                                                        |
| ---------------------------------------- | -------------------------------------------------------- | -------------------------------------------------------------------------------------- |
| WebAssembly modules and their JavaScript | Yes                                                      | Rust from `core/rust-toolchain.toml` and Bun from `package.json`, on Linux             |
| TypeScript output                        | Yes                                                      | Bun and `bun.lock`                                                                     |
| Linux addons                             | Yes                                                      | Rust, and Zig and cargo-zigbuild from [platforms.yml](workflows/platforms.yml)         |
| Windows addons                           | Only with the same MSVC version, in releases after 1.3.0 | Rust, and the MSVC linker and Windows SDK of the runner image                          |
| npm tarballs                             | Yes, in releases after 1.3.0                             | Their contents, and the Node.js and npm versions, because they compress the archive    |
| `npm-provenance.intoto.jsonl`            | No                                                       | The signatures are new for each publication. [Verify them](#verify-release-signatures) |

The `Repeatable builds` workflow compares the first five rows. Two versions are not pinned: the runner image brings the MSVC linker, and `setup-node` installs the latest Node.js 26. The log of the release run names the image and the Node.js version for as long as GitHub keeps it.

Windows addons therefore repeat only with the same MSVC version. Two images of `windows-latest` in December 2026 gave equal code, but the linker recorded other tool versions in the file header. GitHub always runs the current images, so a later repetition needs that MSVC version on another machine.

Up to 1.3.0, the Windows addons contain the build time and a random debug ID. The contents of the other packages can be repeated, but a local Linux build packs the engines as executable files, so the tarball hashes differ.

Use a fresh clone, because the MSVC linker counts the builds in an existing target folder. Leave `RUSTFLAGS`, `CARGO_ENCODED_RUSTFLAGS` and `RUSTC_WORKSPACE_WRAPPER` unset. Cargo hashes even an empty workspace wrapper into the engine. These commands repeat the main package and the Linux x64 package:

```sh
version=1.4.0
git clone --depth 1 --branch "v$version" https://github.com/RentnerKev/RentnerPDF.git release
cd release
bun install --frozen-lockfile --ignore-scripts
bun run build:wasm
bun run build:native --target x86_64-unknown-linux-gnu --zigbuild
bun run build:ts
bun run pack:check

mkdir published
npm pack "@rentnerkev/pdf@$version" "@rentnerkev/pdf-linux-x64-gnu@$version" \
    --ignore-scripts --silent --pack-destination published
sha256sum packages/tarballs/*.tgz published/*.tgz
```

If only the hashes of the tarballs differ, compare their contents:

```sh
for package in "pdf-$version" "pdf-linux-x64-gnu-$version"; do
    mkdir -p "compare/local/$package" "compare/npm/$package"
    tar -xzf "packages/tarballs/rentnerkev-$package.tgz" -C "compare/local/$package"
    tar -xzf "published/rentnerkev-$package.tgz" -C "compare/npm/$package"
done
diff -r compare/local compare/npm && echo 'The contents are equal'
```

To build a target twice and compare the results without a published package, run `bun .github/scripts/ci/repeatable-build.ts --target <triple>`, with `--zigbuild` for Linux targets. It builds the committed `HEAD` in a temporary directory.
