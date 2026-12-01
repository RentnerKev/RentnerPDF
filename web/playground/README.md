# Playground

A local web app to try RentnerPDF in the browser: a TSX editor with examples, a live PDF preview rendered by the WebAssembly engine, and the render's errors, warnings and wrap diagnostics. It runs locally only and is never deployed.

## Run

```sh
bun run build:wasm          # once, and after engine changes (or build:wasm:debug)
bun run playground:dev      # http://127.0.0.1:4173, rebuilds on changes
bun run playground:build    # static build into web/playground/dist (git-ignored)
```

`playground:dev` rebuilds when `web/playground`, `web/src` or the WebAssembly engine in `web/src/wasm/pkg` change (so a new `bun run build:wasm` is picked up); reload the page afterwards. `--port <n>` (`bun run playground:dev -- --port 5000`) picks another port. The editor's module must `export default` a `Document` element, a factory document or a component without props, and may import `@rentnerkev/pdf` only.

## How it works

| Part             | Where                                          | What                                                                                            |
| ---------------- | ---------------------------------------------- | ----------------------------------------------------------------------------------------------- |
| App              | `src/` (React, Tailwind compiled at build)     | Example picker, editor, preview (blob URL in an `<iframe>`), problems panel                     |
| Examples         | `examples/`                                    | Invoice, report, data table, factories; type-checked and rendered by `web/src/tests/playground` |
| Library bundle   | `dist/lib/` from `web/src`                     | `@rentnerkev/pdf` for browsers with its WASM engine in `lib/pkg/` and the fonts in `fonts/`     |
| Server and build | `scripts/playground.ts`, `scripts/playground/` | Bun's bundler; `127.0.0.1` only; `POST /api/transpile` turns the editor's TSX into a module     |

An import map in `index.html` gives the app and the editor's module one `@rentnerkev/pdf` instance. The server only transpiles (`Bun.Transpiler`); rendering happens in the browser, on the main thread.

Limitations of the alpha: a plain textarea editor, no JSX source locations (problems show IR paths and component stacks), no `@rentnerkev/pdf/react` in the editor, and static hosting would need a transpiler in the browser.
