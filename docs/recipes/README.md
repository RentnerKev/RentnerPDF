# Recipes: RentnerPDF in existing projects

Short, runnable setups for the common server stacks (decision D-23 in [05 – API](../planning/05-api.md#d-23--integration-into-existing-projects)). Each recipe lists the install, the configuration and the one pitfall that matters there. What CI checks for each runtime and framework is in the [compatibility matrix](../usage.md#compatibility).

> [!NOTE]
> RentnerPDF is pre-release and not on npm yet. The commands show the published setup; until then, build the packages from source and install the packed tarballs in place of `@rentnerkev/pdf` (see [Install](../usage.md#install) in the usage guide).

| Stack                                        | Recipe                                      | Configuration                                 | Verified                                     |
| -------------------------------------------- | ------------------------------------------- | --------------------------------------------- | -------------------------------------------- |
| Node.js: `node:http`, Express, Fastify, Hono | [Node.js and Bun](node-and-bun.md)          | none                                          | locally                                      |
| Bun: `Bun.serve`                             | [Node.js and Bun](node-and-bun.md#bun)      | none                                          | locally                                      |
| TanStack Start (Vite + Nitro)                | [TanStack Start](tanstack-start.md)         | `rentnerPdf()` in `vite.config.ts`            | CI (Linux, Windows) and a TanstackDummy copy |
| Next.js                                      | [Next.js](nextjs.md)                        | `serverExternalPackages: ['@rentnerkev/pdf']` | locally                                      |
| Cloudflare Workers                           | [Cloudflare Workers](cloudflare-workers.md) | not supported yet                             | –                                            |
| E-invoices: ZUGFeRD 2.1+ and Factur-X        | [ZUGFeRD and Factur-X](zugferd.md)          | `standard`, `attachments`, `facturX`          | CI (veraPDF and Mustang)                     |

## What every recipe shares

- **Install:** `bun add @rentnerkev/pdf` (npm, pnpm and Yarn work the same). The package manager adds the native binary for the platform it installs on (`@rentnerkev/pdf-linux-x64-gnu`, `-win32-x64-msvc`, …). Install and build on the platform you run on, as with `sharp`: a lockfile or `node_modules` from another OS lacks the right binary.
- **One engine per process:** `createEngine()` loads fonts and the theme once; keep it in a module variable and reuse it for every request. Renders run off the event loop on the native engine.
- **Responses:** `engine.render()`, `renderToPdf()` and `renderDetailed().pdf` return a `Uint8Array` backed by an `ArrayBuffer` (`PdfBytes`), which `new Response(pdf)`, Node's `response.end(pdf)` and the frameworks' `send` accept as it is.
- **Server rendering:** the engine needs Node.js 22.14+ or Bun 1.4+ with the native addon. Keep `@rentnerkev/pdf`, `/react` and `/node` out of browser code unless you build a [browser preview](../usage.md#browser-preview) on purpose (WebAssembly in a Web Worker; `/node` never); `@rentnerkev/pdf/tailwind-merge`, `@rentnerkev/pdf/tailwind.css` and type-only imports are fine anywhere.
- **macOS:** there is no native macOS binary; `createEngine()` falls back to the WebAssembly engine when `@rentnerkev/pdf-wasm` is installed (`bun add @rentnerkev/pdf-wasm`), which renders the same bytes on the calling thread.

The checks behind the table: after `bun run build:native` and `bun run pack:packages`, `bun run pack:framework` installs the packed tarballs from a local registry into the TanStack Start fixture (`.github/fixtures/tanstack-start`), builds it with Nitro's `node-server` and `bun` presets, runs each output away from the project and checks the PDF route, the client bundle and `vite dev`; CI runs the same on Linux and Windows. `bun .github/scripts/ci/framework-smoke.ts --index packages/index.json --project <dir> --route <path> --relay-npm` checks an existing Bun project in place (local only; `--relay-npm` passes the metadata of its other `@rentnerkev` packages on to npm).
