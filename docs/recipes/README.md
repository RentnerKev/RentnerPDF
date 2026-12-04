# Recipes: RentnerPDF in existing projects

Each recipe covers installation, configuration and common pitfalls for a supported or experimental server setup. The [compatibility matrix](../usage.md#compatibility) lists the runtimes and frameworks checked in CI.

| Stack                                        | Recipe                                      | Configuration                                         | Verified                  |
| -------------------------------------------- | ------------------------------------------- | ----------------------------------------------------- | ------------------------- |
| Node.js: `node:http`, Express, Fastify, Hono | [Node.js and Bun](node-and-bun.md)          | none                                                  | locally                   |
| Bun: `Bun.serve`                             | [Node.js and Bun](node-and-bun.md#bun)      | none                                                  | locally                   |
| Deno                                         | [Node.js and Bun](node-and-bun.md#deno)     | `--allow-read --allow-env` (`--allow-ffi` for native) | CI (Linux)                |
| TanStack Start (Vite + Nitro)                | [TanStack Start](tanstack-start.md)         | `rentnerPdf()` in `vite.config.ts`                    | CI (Linux, Windows)       |
| Next.js                                      | [Next.js](nextjs.md)                        | `serverExternalPackages: ['@rentnerkev/pdf']`         | CI (Linux)                |
| Cloudflare Workers (Wrangler)                | [Cloudflare Workers](cloudflare-workers.md) | fonts as Data modules, `defaultFont: false`           | CI (Linux, local workerd) |
| E-invoices: ZUGFeRD 2.1+ and Factur-X        | [ZUGFeRD and Factur-X](zugferd.md)          | `standard`, `attachments`, `facturX`                  | CI (veraPDF and Mustang)  |

## What every recipe shares

- **Install:** `bun add @rentnerkev/pdf` (npm, pnpm and Yarn work the same). The package includes all native bindings and WebAssembly. The runtime loads the binary for its operating system, CPU architecture and Linux libc.
- **One engine per process:** `createEngine()` loads fonts and the theme once; keep it in a module variable and reuse it for every request. Renders run off the event loop on the native engine.
- **Responses:** `engine.render()`, `renderToPdf()` and `renderDetailed().pdf` return a `Uint8Array` backed by an `ArrayBuffer` (`PdfBytes`), which `new Response(pdf)`, Node's `response.end(pdf)` and the frameworks' `send` accept as it is.
- **Server rendering:** the engine needs Node.js 22.14+ or Bun 1.4+ with the native addon. Keep `createEngine()`, `render()`, `renderToPdf()` and `/node` out of browser code unless you build a [browser preview](../usage.md#browser-preview) on purpose (WebAssembly in a Web Worker; `/node` never). Components, factories, `rentnerPdfMergeConfig`, `createWorkerEngine()`, `@rentnerkev/pdf/tailwind.css` and type-only imports are fine anywhere.
- **macOS:** `createEngine()` uses the bundled WebAssembly engine and renders on the calling thread.

The checks behind the table: after `bun run build:native` and `bun run pack:packages`, `bun run pack:framework` installs the `@rentnerkev/pdf` tarball from a local registry into the TanStack Start fixture (`.github/fixtures/tanstack-start`), builds it with Nitro's `node-server` and `bun` presets, runs each output away from the project and checks the PDF route, the client bundle and `vite dev`, and that the Vite plugin rejects a client page that renders with the engine; CI runs the same on Linux and Windows. `bun run pack:nextjs` does the same with the Next.js fixture (`.github/fixtures/nextjs`): `next build` with `output: 'standalone'`, once with all native bindings and once with only the host's, each server run away from the project with the App Router and Pages Router routes rendering on both engines; CI runs it on Linux. `bun run pack:workerd` installs the tarball into the Cloudflare Workers fixture (`.github/fixtures/cloudflare-workers`), bundles it with `wrangler deploy --dry-run` and renders its invoice with `wrangler dev` in local workerd; CI runs it on Linux. `bun .github/scripts/ci/framework-smoke.ts --index packages/index.json --project <dir> --route <path> --relay-npm` checks an existing Bun project in place (local only; `--relay-npm` passes the metadata of its other `@rentnerkev` packages on to npm).
