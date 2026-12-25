# Playground

A web app to try RentnerPDF in the browser: a TypeScript editor with examples and completion of the package's exports, a live PDF preview rendered by the WebAssembly engine in a Web Worker, and the render's errors, warnings and wrap diagnostics with the source lines they come from. The development server also previews an application's own document files. It runs locally; the static build works from any path but is not deployed (see [Hosting](#hosting)).

## Run

```sh
bun run build:wasm          # once, and after engine changes (or build:wasm:debug)
bun run playground:dev      # http://127.0.0.1:4173, rebuilds and reloads on changes
bun run playground:dev -- --file ../my-app/src/pdf/invoice.tsx   # also preview an app's document file
bun run playground:build    # static build into web/playground/dist (git-ignored)
```

`playground:dev` rebuilds when `web/playground`, `web/src` or the WebAssembly engine in `web/src/wasm/pkg` change (so a new `bun run build:wasm` is picked up). Open pages reload by themselves and keep the selected document and the edits of an example. A failed rebuild shows its message above the problems and keeps the last build. `--port <n>` picks another port.

The editor's module must `export default` a `Document` element, a factory document or a component without props, and may import `@rentnerkev/pdf` only.

## Editor

CodeMirror 6 with TypeScript and TSX highlighting, bracket matching, folding, search (`Ctrl+F`) and undo history. `Tab` indents; `Esc`, then `Tab` leaves the editor.

Typing or `Ctrl+Space` completes the exports of `@rentnerkev/pdf` (components, factories, constants) and adds the name to the module's import. Problems with a location in the current file are marked in the text and the gutter.

There is no type checking or hover information: TypeScript 7 has no JavaScript API for a language service in the browser.

## Problems and source locations

Each problem names the file and line it comes from; a click moves the editor's cursor there (for an app file, it opens that file first).

| Problem                                                       | Location                                                                                              |
| ------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------- |
| Syntax error (editor)                                         | Line and column from the transpiler                                                                   |
| Build error (app file)                                        | File, line and column in the app                                                                      |
| Engine error (`RentnerPdfError` with `code` and field `path`) | The JSX element's line (`error.source`), else the stack frame of the module, else the component stack |
| Thrown error in the document's code                           | The line that threw (stack frame of the module), else the component stack                             |
| Warning or wrap diagnostic                                    | The JSX element's line (`source`)                                                                     |

JSX elements carry their file and line because the editor's module and app files are compiled with the development JSX transform (`jsxDEV` with `fileName` and `lineNumber`), which the engine reports as `source`.

## App files

`--file <path>` (repeatable, with `--dev`) previews an application's own document files: they appear under "App files" in the document picker. The development server bundles each file with its imports (Bun's bundler; TypeScript and JSX through Sucrase, which keeps lines), keeps `@rentnerkev/pdf` shared with the playground, and rebuilds when the file or one of its imports changes; the preview then renders again without a page reload. App files are read-only in the playground: edit them in the app's own editor. Labels are relative to the nearest `package.json`.

Limitations: an error thrown in an imported file is located through the component stack (the bundle's lines differ from the source; source maps are not used yet), and documents for `@rentnerkev/pdf/react` are not supported.

The server listens on `127.0.0.1` only, checks the `Host` header, answers its `/api/` routes only to requests from its own page and serves an app's sources only for files that are part of that app file's build.

## How it works

| Part             | Where                                                                      | What                                                                                                                                       |
| ---------------- | -------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| App              | `src/` → `dist/lib/main.js` (React, Tailwind compiled at build)            | Document picker, editor, preview (`usePdf` with an object URL in an `<iframe>`), problems panel                                            |
| Editor           | `src/lib/editor/` (own chunk)                                              | CodeMirror, completion of package exports, problem markers                                                                                 |
| Transpiler       | `src/lib/transpile/` (own chunk)                                           | Sucrase in the browser: TSX to a module with the same lines                                                                                |
| Render worker    | `src/render-worker.ts` → `dist/lib/render-worker.js`                       | `serveRenderWorker()`: the WASM engine from `lib/pkg/` and the fonts from `fonts/`                                                         |
| Examples         | `examples/`                                                                | Invoice, report, data table, factories; type-checked and rendered by `web/src/tests/playground`                                            |
| Library entries  | `dist/lib/index.js`, `jsx-runtime.js`, `jsx-dev-runtime.js` from `web/src` | `@rentnerkev/pdf` for the editor's module, through the import map                                                                          |
| Server and build | `scripts/playground.ts`, `scripts/playground/`                             | Bun's bundler (one build, shared chunks); with `--dev`: reload events (`/api/events`, server-sent events) and app files (`/api/app-files`) |

One build with code splitting gives the app, the worker and the library entries shared modules, so the import map in `index.html` hands the editor's module the app's `@rentnerkev/pdf` instance. The editor's source is transpiled in the page, evaluated as a module and rendered in the worker (`createWorkerEngine` from `@rentnerkev/pdf`), so the editor stays responsive during large renders. Every URL is relative, and static builds hold no development server code.

## Hosting

Issue #81 asked to evaluate built-in transpilation and static hosting separately.

**Built-in transpilation: adopted.** The local server used to transpile the editor's source (`Bun.Transpiler`), which does not keep line numbers. Sucrase in the browser keeps them, so element and stack locations match the editor, and the playground needs no server. Sucrase loads in its own chunk (about 209 KB, 47 KB gzip).

**Static hosting: verified, not deployed.** `bun run playground:build` gives static files that work below any path. The `Playground` workflow serves them with a plain file server below `/RentnerPDF/`, as a project page would be served, and runs the end-to-end tests (`tests/e2e/fixtures/playground`) in Chromium and Firefox: rendering, syntax, engine and thrown errors with their lines, warnings and completion. It also runs the development server with an app file. A public deployment is a publication decision for the maintainer and is not enabled. It would need a Pages workflow (release WebAssembly build, `playground:build`, upload), third-party notices for the bundled React, CodeMirror, Lezer and Sucrase, and a host that serves `.wasm` as `application/wasm`.
