# Recipes: RentnerPDF in existing projects

Each recipe covers installation, configuration and common pitfalls for a supported or experimental setup. The [compatibility matrix](../usage.md#compatibility) lists the runtimes and frameworks checked in CI.

| Stack                                            | Recipe                                        | Configuration                                          | Verified                        |
| ------------------------------------------------ | --------------------------------------------- | ------------------------------------------------------ | ------------------------------- |
| Node.js: `node:http`, Express, Fastify, Hono     | [Node.js and Bun](node-and-bun.md)            | none                                                   | locally                         |
| Bun: `Bun.serve`                                 | [Node.js and Bun](node-and-bun.md#bun)        | none                                                   | locally                         |
| Deno                                             | [Node.js and Bun](node-and-bun.md#deno)       | `--allow-read --allow-env` (`--allow-ffi` for native)  | CI (Linux)                      |
| TanStack Start (Vite + Nitro)                    | [TanStack Start](tanstack-start.md)           | `rentnerPdf()` in `vite.config.ts`                     | CI (Linux, Windows)             |
| Next.js                                          | [Next.js](nextjs.md)                          | `serverExternalPackages: ['@rentnerkev/pdf']`          | CI (Linux)                      |
| Cloudflare Workers (Wrangler)                    | [Cloudflare Workers](cloudflare-workers.md)   | fonts as Data modules, `defaultFont: false`            | CI (Linux, local workerd)       |
| E-invoices: ZUGFeRD 2.1+, Factur-X and XRechnung | [ZUGFeRD, Factur-X and XRechnung](zugferd.md) | `eInvoice`, `getInvoiceFile()`, `validateXmlInvoice()` | CI (veraPDF, Mustang and KoSIT) |
| E-invoices in the browser: `PdfViewer`           | [E-invoices in the viewer](invoice-viewer.md) | `toolbar={{ invoice: true }}`                          | CI (Chromium, Firefox)          |

## What every recipe shares

- **Install:** `bun add @rentnerkev/pdf` installs the SDK and WebAssembly. The package manager also selects the optional native package for its operating system, CPU architecture and Linux libc.
- **One engine per process:** all requests share an engine, which loads its fonts and the theme once. [`configurePdf()`](../usage.md#one-setup-for-all-renders) sets it up. Renders run off the event loop on the native engine.
- **Responses:** `engine.render()`, `renderToPdf()` and `renderDetailed().pdf` return a `Uint8Array` backed by an `ArrayBuffer` (`PdfBytes`), which `new Response(pdf)`, Node's `response.end(pdf)` and the frameworks' `send` accept as it is.
- **Server rendering:** the engine needs Node.js 22.14+ or Bun 1.4+ with the native addon. Keep `createEngine()`, `render()`, `renderToPdf()` and `/node` out of browser code unless you build a [browser preview](../usage.md#browser-preview) on purpose (WebAssembly in a Web Worker; `/node` never). Components, factories, `rentnerPdfMergeConfig`, `configurePdf()`, `createWorkerEngine()`, `@rentnerkev/pdf/tailwind.css` and type-only imports are fine anywhere.
- **macOS:** `createEngine()` uses the bundled WebAssembly engine and renders on the calling thread.

After building the engines and running `bun run pack:packages`, `bun run pack:framework` and `bun run pack:nextjs` install the staged packages from a local registry. They check that the standalone outputs trace the matching addon and render independently on both engines. `bun run pack:nextjs` also runs the [Next.js example](../../examples/nextjs/README.md) in Chromium and Firefox, and `bun run pack:framework --example` the [TanStack Start example](../../examples/tanstack-start/README.md). `bun run pack:workerd` checks the Cloudflare Workers fixture with `wrangler deploy --dry-run` and renders its invoice in local workerd. `bun tests/e2e/scripts/framework-smoke.ts --index packages/index.json --project <dir> --route <path> --relay-npm` checks an existing Bun project in place and relays metadata for its other `@rentnerkev` packages to npm.
