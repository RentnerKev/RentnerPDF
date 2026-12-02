# 09 – CI/CD, releases, naming, distribution, documentation

Status: **Accepted (30.11.2026)** with the publication gate below. Decisions: D-16 (package naming), D-17 (versioning and release flow), D-18 (Rust crate publication), D-19 (license).

The sibling `@rentnerkev` packages already have a mature GitHub setup (Conventional Commit PR titles, autofix.ci, CodeQL, Gitleaks, Scorecard, Dependabot with cooldown, git-cliff notes, release banner, OIDC publishing from a published GitHub release with provenance and integrity checks). RentnerPDF reuses that design and extends it for native artifacts. RentnerProxy is the canonical reference for the Rust parts of the workflows.

## D-16 – Package naming and distribution

| Artifact                 | Name                                       | Notes                                                                                                                                |
| ------------------------ | ------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------ |
| Main npm package         | `@rentnerkev/pdf`                          | Consistent with `@rentnerkev/table`, `@rentnerkev/select`, …                                                                         |
| Native platform packages | `@rentnerkev/pdf-<platform>`               | `win32-x64-msvc`, `win32-arm64-msvc`, `linux-x64-gnu`, `linux-x64-musl`, `linux-arm64-gnu`, `linux-arm64-musl` (napi-rs conventions) |
| WASM package             | `@rentnerkev/pdf-wasm` (name follows D-06) | Kept out of the main tarball so Node users do not download it                                                                        |
| Rust crate               | `rentnerpdf`                               | Facade crate; internal crates `rentnerpdf-*`                                                                                         |
| Docs site slug           | `pdf`                                      | Same website as the other packages, `/docs/pdf` and `/ai/pdf`                                                                        |
| Optional unscoped alias  | `rentnerpdf` on npm                        | Only if squatting becomes a risk; a thin re-export, never a fork                                                                     |

Name availability is checked in [02 – Market](02-market.md#name-availability).

Distribution model:

- Native binaries ship as `optionalDependencies` with `os`/`cpu`/`libc` fields; package managers install only the matching one. No `postinstall`, no network downloads.
- If no native binary matches (exotic platform, broken optional-dependency install), the loader falls back to the WASM package when it is installed and logs a one-time hint. The main package declares `@rentnerkev/pdf-wasm` as an optional peer dependency of the exact same version (since Phase 1 step 5b), so strict layouts such as pnpm's let it import the WASM package that a consumer installs next to it.
- Known package-manager pitfall: lockfiles generated on one OS may omit other platforms' optional dependencies. The usage guide and the recipes tell users to install on the platform they run on; CI installs fresh on every platform (a test with a lockfile from another OS is still open).

### Supported platforms (v1 target)

| Runtime       | v1 target                                                                                                                                                                           | State on `main` (02.12.2026)                                                                                                              |
| ------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------- |
| Node.js       | All LTS lines in support at release time (today: 22, 24, 26; Node 22 reaches end of life on 30.04.2027, so 1.0 will likely start at 24)                                             | `engines` allows 22.14+; CI runs Node.js 24 only                                                                                          |
| Bun           | Current stable minor and the previous one; own CI lane (napi-rs rates Bun "best effort")                                                                                            | Bun 1.4.5: the test suite, consumer installs (glibc Linux, Windows) and the TanStack Start `bun` preset                                   |
| Deno          | Native addon via npm (`nodeModulesDir`, `--allow-ffi`), tested in CI; Deno Deploy uses WASM                                                                                         | Not tested                                                                                                                                |
| Browsers      | WASM build, last two versions of Chromium and Firefox (Safari is not tested: no Apple CI)                                                                                           | Worker engine and `usePdf` since Phase 4; no browser job yet: the worker protocol runs in Bun, the `worker` entry is bundled for browsers |
| Edge runtimes | WASM build on Cloudflare Workers (128 MB memory, CPU-time limits per plan) with documented document-size guidance; Vercel Edge is not a target (Vercel recommends its Node runtime) | Not supported yet: needs the `workerd` export condition (moved on in Phase 3)                                                             |

Operating systems/CPUs: Windows and Linux (glibc and musl) on x64 and ARM64 natively, six native packages. macOS runs on the WebAssembly backend (`backend: 'auto'` falls back to it): no native darwin packages and no Apple runners in any workflow (maintainer decision, 01.12.2026). Native macOS packages can return later if Apple CI becomes acceptable. The user-facing state per runtime, platform and framework, with what CI checks for each, is the [compatibility matrix](../usage.md#compatibility) of the usage guide.

## D-17 – Versioning and release flow

| Option                                                                               | Pros                                                                          | Cons                                         |
| ------------------------------------------------------------------------------------ | ----------------------------------------------------------------------------- | -------------------------------------------- |
| A. Lockstep: one version for main, platform and WASM packages (and the facade crate) | Simple mental model, required by the napi loader anyway (exact version match) | Rust crate bumps even when only TS changes   |
| B. Independent versions for npm and crates                                           | Accurate per-artifact SemVer                                                  | Compatibility matrix, more release machinery |

**Recommendation:** A for all npm packages (mandatory in practice). For the Rust crate, lockstep until 1.0, then reassess (D-18).

### Publication gate (maintainer requirement, 30.11.2026)

Each npm publication, the `0.1.0` bootstrap, Trusted Publisher setup, and any dist-tag change require the maintainer's explicit approval. The maintainer publishes a stable GitHub release `vX.Y.Z` from a tested `main` commit, and a required reviewer approves the protected `npm-publish` environment. PRs and ordinary Platforms runs verify distribution using tarballs, `npm publish --dry-run` and a local registry.

1. Verify the repository, release and tag, the exact tagged commit on `main`, and the version in the committed private source manifest.
2. Reuse Platforms to build six native variants and WebAssembly, build TypeScript once, and assemble eight npm tarballs. The package index and all SHA-512 digests are recorded alongside the commit. The platform and framework tests install from the same immutable artifact that the protected jobs download.
3. For `v0.1.0`, use the environment's `NPM_BOOTSTRAP_TOKEN` to stage the six native variants and WASM. The maintainer approves them with 2FA. Rerun the protected staging job to verify those public versions and stage the main package for its own 2FA approval.
4. Beginning with `v1.0.0`, use a Trusted Publisher per package. The protected OIDC job publishes the native and WebAssembly packages with provenance, verifies their integrity and visibility on npm, and publishes the main package last.
5. After publication, install the exact versions from the public npm registry and render on Linux and Windows. Prepare the English notes with git-cliff and use the shared release banner. [Maintainer runbook](../../.github/AUTOMATION.md#npm-releases)

Staged publishing requires npm CLI 11.15.0 or later and Node.js 22.14.0 or later. Release jobs use npm 11.18.0 and Node.js 24. A rerun accepts an existing stage or published version only if it matches the tested tarball. [Staged publishing](https://docs.npmjs.com/staged-publishing/) · [Trusted Publishing](https://docs.npmjs.com/trusted-publishers/)

Pre-1.0 (once publication is approved): versions `0.y.z` are published to `latest` with an "experimental" badge; breaking changes bump `y`. A `next` dist-tag for snapshot builds from `main` is optional and only added if early adopters need it.

## D-18 – Publish the Rust crate?

| Option                                                         | Pros                                                               | Cons                                                |
| -------------------------------------------------------------- | ------------------------------------------------------------------ | --------------------------------------------------- |
| A. npm only                                                    | Smallest public surface, freedom to refactor Rust internals        | Misses Rust users and future bindings (Python, CLI) |
| B. Publish `rentnerpdf` facade crate from 0.x on               | Rust community adoption, external contributors, early API feedback | Second public API to keep stable                    |
| C. Publish once the IR and core API stabilize (around 0.6–0.9) | Best of both                                                       | Delays Rust-side feedback                           |

**Recommendation:** C. Reserve nothing artificially; publish when there is a useful crate. Internal crates stay `publish = false` until they have an independent reason to exist publicly.

**Decision (02.12.2026):** A, npm only for now. A crates.io release is revisited after 1.0; it also needs krilla 0.9, which removes the git dependency (crates.io refuses crates with git dependencies). The crate's public modules (`text`, `markup`) stay as they are for tests and tools until then.

## D-19 – License

The sibling packages use MIT. Rust crates often use `MIT OR Apache-2.0` (Apache-2.0 adds an explicit patent grant). All candidate dependencies are MIT/Apache-2.0/ISC/Zlib/BSD/Unicode-3.0 and compatible with an MIT-licensed project.

**Decision (maintainer, 30.11.2026):** **MIT** for the whole repository, consistent with the other `@rentnerkev` packages (npm package and Rust crates). Bundled default fonts keep their own license (SIL OFL 1.1) with the license file shipped alongside. `cargo-deny` enforces the allowed dependency license list.

## CI/CD workflows

| Workflow               | Trigger                                                                                                     | Content                                                                                                                                                                                                                                                                                                                                                 |
| ---------------------- | ----------------------------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `ci.yml`               | PR, main, manual                                                                                            | Rust: fmt, clippy (deny warnings), tests, doc tests. TS: typecheck, oxlint, bun fmt check, `bun test`, type tests. Native build + tests on Linux x64. IR contract fixtures and generated-type drift check                                                                                                                                               |
| `platforms.yml`        | PR (path-filtered to core/bindings/packaging), main, manual                                                 | Builds the six native targets and the WASM package, assembles the npm packages (dry-run publish), installs them from a local registry on matching runners (npm, pnpm, Yarn, Bun; Node.js 24 and Bun; Alpine containers for musl) and builds and runs the TanStack Start fixture on Linux and Windows. Planned: Playwright tests of the WASM build, Deno |
| `rendering.yml`        | PR touching core, fixtures or fonts; main, manual                                                           | Display-list snapshots, visual regression (hayro) and determinism on Linux and Windows; the corpus PDFs of both must be byte-identical                                                                                                                                                                                                                  |
| `standards.yml`        | PR touching core, web/src or fixtures; main, manual                                                         | veraPDF (PDF/A-3b, PDF/UA-1) and Mustang (ZUGFeRD) on Linux. Planned: cross-viewer rendering (PDFium)                                                                                                                                                                                                                                                   |
| `performance.yml`      | PR (also on label and body changes) and main: `pull-request` tier on Linux; weekly and manual: every budget | Performance budgets (D-13): binary sizes and S2 memory on every PR; S12 memory, S13 event-loop bound, S14 and time ratios weekly on Linux and Windows; explicit acceptance by label and justification. Instruction-count tracking (D-12) waits for the CodSpeed account                                                                                 |
| `benchmark-report.yml` | Weekly, manual, PR label `benchmark-report`                                                                 | Full benchmark run on hosted Linux runners; generated `docs/benchmarks.md` and raw JSON as an artifact                                                                                                                                                                                                                                                  |
| `fuzz.yml`             | PR touching core, main, manual                                                                              | Time-boxed cargo-fuzz runs, corpus artifacts                                                                                                                                                                                                                                                                                                            |
| `npm-publish.yml`      | Published stable GitHub release                                                                             | Verified Platforms artifacts, protected npm staging or OIDC publication, and a public consumer smoke after OIDC                                                                                                                                                                                                                                         |
| Security set           | As in sibling packages                                                                                      | CodeQL (JS/TS, Rust, Actions), Gitleaks, dependency review, `cargo-deny` + `bun audit` (scheduled), Scorecard, actionlint + workflow security lint, Dependabot (`bun`, `cargo`, `github-actions`, cooldown 1 day)                                                                                                                                       |
| `autofix.yml`          | PR, main                                                                                                    | `bun fmt` and `cargo fmt` (and safe `clippy --fix` if it proves stable) via autofix.ci, excluding generated files and `.github`                                                                                                                                                                                                                         |

Build and test matrix (based on the napi-rs package template, adjusted):

| Target              | Build                                                  | Execute tests on (`platforms.yml`, 02.12.2026)                                                                                             |
| ------------------- | ------------------------------------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------ |
| win32-x64-msvc      | `windows-latest`                                       | `windows-latest`                                                                                                                           |
| win32-arm64-msvc    | `windows-latest` (cross)                               | `windows-11-arm`                                                                                                                           |
| linux-x64-gnu       | `ubuntu-latest`, `--use-napi-cross` (glibc 2.17 floor) | `ubuntu-latest`                                                                                                                            |
| linux-arm64-gnu     | `ubuntu-latest`, `--use-napi-cross`                    | `ubuntu-24.04-arm`                                                                                                                         |
| linux-x64-musl      | `ubuntu-latest`, `cargo zigbuild`                      | `node:24-alpine` container                                                                                                                 |
| linux-arm64-musl    | `ubuntu-latest`, `cargo zigbuild`                      | `ubuntu-24.04-arm` + `node:24-alpine`                                                                                                      |
| WASM (wasm-bindgen) | `ubuntu-latest`                                        | `ubuntu-latest` with Node.js and Bun, directly and through the worker protocol; planned: Playwright (Chromium, Firefox), workerd/Miniflare |

The consumer jobs install each package, create an engine and compare its `Engine.version` with the package version. Rendering runs natively in `ci.yml` (Linux x64), `rendering.yml` (Linux and Windows x64) and the framework job (Linux and Windows x64), and on WASM in the parity tests and the WASM consumer job.

GitHub's ARM64 Linux and Windows runners are free for public repositories since 08/2025. napi-rs marks its cross-compilation modes as experimental; every cross-built artifact is executed on matching hardware before release. Cross-compiling alone is not a passed test.

- Caches are separated by trust level: PR caches never feed release jobs. Release builds start from clean caches or verified, release-only caches.

## Documentation and playground

| Deliverable          | Content                                                                                                                                                                                                              |
| -------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| README               | Purpose, feature overview, install, 10-line quick start, platform table, links. Short, per Rentner-Rules                                                                                                             |
| `docs/usage.md`      | Main guide shipped in the npm package and rendered on the RentnerPackages website (all site locales)                                                                                                                 |
| API reference        | Generated from the published `.d.ts` files; Rust docs on docs.rs once the crate is published                                                                                                                         |
| `@rentnerkev/pdf/ai` | Same read-only documentation helpers as the sibling packages                                                                                                                                                         |
| Recipes              | Invoice (DIN 5008), report with charts, multi-page tables, ZUGFeRD attachment, fonts and i18n, serverless/edge setup, migration from React-PDF and pdfmake                                                           |
| Benchmarks page      | Generated from the benchmark system (06)                                                                                                                                                                             |
| Playground           | Browser app using the WASM build: code editor with TSX, examples gallery, live preview via the browser's PDF viewer, timing panel, shareable links (code compressed in the URL fragment, nothing stored server-side) |

The playground lives in `playground/` with its own `package.json`, like the sibling packages, and is deployed together with the docs site. It doubles as the browser smoke test for the WASM build.
