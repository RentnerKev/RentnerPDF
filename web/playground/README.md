# Playground

A local web app to try RentnerPDF in the browser: a TSX editor with examples, a live PDF preview rendered by the WebAssembly engine in a Web Worker, and the render's errors, warnings and wrap diagnostics. It runs locally only and is never deployed.

## Run

```sh
bun run build:wasm          # once, and after engine changes (or build:wasm:debug)
bun run playground:dev      # http://127.0.0.1:4173, rebuilds on changes
bun run playground:build    # static build into web/playground/dist (git-ignored)
```

`playground:dev` rebuilds when `web/playground`, `web/src` or the WebAssembly engine in `web/src/wasm/pkg` change (so a new `bun run build:wasm` is picked up); reload the page afterwards. `--port <n>` (`bun run playground:dev -- --port 5000`) picks another port. The editor's module must `export default` a `Document` element, a factory document or a component without props, and may import `@rentnerkev/pdf` only.

## How it works

| Part             | Where                                                                      | What                                                                                                                   |
| ---------------- | -------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------- |
| App              | `src/` → `dist/lib/main.js` (React, Tailwind compiled at build)            | Example picker, editor, preview (`usePdf` with an object URL in an `<iframe>`), problems panel                         |
| Render worker    | `src/render-worker.ts` → `dist/lib/render-worker.js`                       | `serveRenderWorker()`: the WASM engine from `lib/pkg/` and the fonts from `fonts/`                                     |
| Examples         | `examples/`                                                                | Invoice, report, data table, factories; type-checked and rendered by `web/src/tests/playground`                        |
| Library entries  | `dist/lib/index.js`, `jsx-runtime.js`, `jsx-dev-runtime.js` from `web/src` | `@rentnerkev/pdf` for the editor's module, through the import map                                                      |
| Server and build | `scripts/playground.ts`, `scripts/playground/`                             | Bun's bundler (one build, shared chunks); `127.0.0.1` only; `POST /api/transpile` turns the editor's TSX into a module |

One build with code splitting gives the app, the worker and the library entries shared modules, so the import map in `index.html` hands the editor's module the app's `@rentnerkev/pdf` instance. The server only transpiles (`Bun.Transpiler`); the module is evaluated on the page and rendered in the worker (`createWorkerEngine` from `@rentnerkev/pdf/worker`), so the editor stays responsive during large renders.

Limitations of the alpha: a plain textarea editor, no JSX source locations (problems show IR paths and component stacks), no `@rentnerkev/pdf/react` documents in the editor, and static hosting would need a transpiler in the browser.
