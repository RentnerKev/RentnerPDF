# Cloudflare Workers and other edge runtimes

**Not supported yet.** The WebAssembly engine itself runs in `workerd` (checked in Phase 1 with the wasm-bindgen glue, the `.wasm` file as a compiled module and the fonts as data modules), but `createEngine()` cannot set it up inside a bundled Worker in this release:

- the WebAssembly loader imports `@rentnerkev/pdf-wasm` by a computed specifier, so Wrangler, esbuild and Nitro's edge presets leave the glue out of the bundle;
- the default fonts are read from files next to the package's code, which a Worker does not have.

The same applies to TanStack Start's or Nitro's `cloudflare-*` presets and to Next.js' edge runtime. Until a release supports them, render PDFs in a Node.js or Bun service ([recipe](node-and-bun.md)) and call it from the Worker.

Planned (D-23): a `workerd` export condition of `@rentnerkev/pdf` that imports the glue statically, takes the `.wasm` file as a Worker module and the fonts as bytes the Worker bundles (`createEngine({ backend: 'wasm', wasmModule, fonts, defaultFont: false })`), with a Miniflare check in CI.
