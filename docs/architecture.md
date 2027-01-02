# Architecture

RentnerPDF is a TypeScript package with a Rust engine. Applications describe a document in JSX or with functions, and the engine lays it out and writes the PDF. A separate viewer reads PDFs in the browser.

The public interfaces are documented in the [usage guide](usage.md). The [security model](security-model.md) covers trust boundaries and threats.

## Actors

| Actor                | What it does                                                                                          |
| -------------------- | ----------------------------------------------------------------------------------------------------- |
| Application          | Creates the engine, sets fonts, theme and limits, builds documents, loads assets and delivers the PDF |
| Person using the app | Supplies data, images or PDFs through the application and opens PDFs in the viewer                    |
| JavaScript runtime   | Runs the package in Node.js, Bun, Deno, a browser or Cloudflare Workers                               |
| Signer and timestamp | Optional services that the application calls from the callbacks of `@rentnerkev/pdf/signing`          |
| GitHub Actions       | Builds, tests and publishes the packages                                                              |
| npm                  | Distributes the packages and stores their provenance                                                  |

## Components

```mermaid
flowchart LR
    App[Application] -->|JSX, functions or React| TS[TypeScript package]
    App -->|fonts, images, SVG, PDF bytes| TS
    TS -->|IR or markup + asset bytes| B{Binding}
    B -->|Node-API| N[Native engine]
    B -->|WebAssembly| W[WebAssembly engine]
    N --> PDF[PDF bytes]
    W --> PDF
    App -->|PDF or document| V[PDF viewer]
    V -->|messages| VW[Viewer worker<br>WebAssembly]
    VW -->|pixels, text, links| V
```

| Component             | Path                                                    | Task                                                                                                     |
| --------------------- | ------------------------------------------------------- | -------------------------------------------------------------------------------------------------------- |
| Document authoring    | `web/src/jsx`, `web/src/components`, `web/src/react`    | Turns JSX, functions or React components into the IR or into markup                                      |
| QR codes              | `web/src/qr`                                            | Encodes a text and writes the code as an SVG with one path                                               |
| Engine wrapper        | `web/src/engine`                                        | Creates engines, checks options, encodes documents and maps errors                                       |
| Form fields           | `core/src/forms.rs`, `core/src/output/forms.rs`         | Draws the fields for the PDF and the live preview, and writes them as an interactive form                |
| Bindings (TypeScript) | `web/src/native`, `web/src/wasm`                        | Load the native addon or the WebAssembly module                                                          |
| Bindings (Rust)       | `core/src/bindings`                                     | Node-API and WebAssembly interfaces of the engine                                                        |
| Engine                | `core/src/engine.rs` and the modules below `core/src`   | Validates, styles, lays out and writes documents                                                         |
| Page export           | `core/src/page_export`, `web/src/engine/page-export.ts` | Copies pages of one or several existing PDFs into a new one, with their links, form fields and bookmarks |
| Encryption            | `core/src/encryption`, `core/src/crypto`                | Protects a finished PDF of the engine with a password. The viewer uses the same AES and SHA-2 code       |
| Render worker         | `web/src/worker`                                        | Runs the WebAssembly engine in a Web Worker                                                              |
| PDF viewer            | `web/src/viewer`, `core/src/viewer`                     | Draws, searches, fills and annotates PDFs in its own worker. The React interface is in `web/src/react`   |
| Live preview          | `web/src/preview`, `core/src/preview`                   | Draws the pages of a changing document on a canvas, without writing a PDF                                |
| Signing               | `web/src/signing.ts`                                    | Adds a PAdES signature through callbacks. Needs two optional npm packages                                |
| Theme files           | `web/src/theme`, `@rentnerkev/pdf/node`                 | Reads the CSS theme of the application from disk, on the server only                                     |

The Rust crate has no third-party runtime or build dependencies. The npm package has none either. React and the two signing packages are optional peer dependencies.

## Rendering a PDF

1. **Author.** The package evaluates the components and creates the intermediate representation (IR), a versioned JSON document. React components become a small markup dialect instead. Images, SVGs and letterheads stay separate byte buffers that the document refers to by number.
2. **Choose a backend.** `createEngine()` loads the native addon. If it is not available, the engine runs as WebAssembly. Both use the same Rust code.
3. **Decode.** The engine checks the size, parses the IR or markup, validates every field and counts nodes, pages and depth against the [limits](usage.md#resource-limits).
4. **Load assets.** It reads image headers before decoding, converts SVGs to vector drawings and measures the work of a letterhead before opening it.
5. **Style.** It resolves `className`, `style` and the theme into computed styles.
6. **Lay out.** It shapes the text, calculates sizes and breaks the content into pages. Every step places content or moves to the next page, so pagination always ends.
7. **Write.** It turns the positioned drawing operations (the display list) into PDF objects and compresses them. For PDF/A and PDF/UA it checks the rules of the standard while writing.

A failed step returns an error with a stable code and the path in the document. A render can be canceled between pages and paragraphs.

## Viewing a PDF

1. `PdfViewer` or `openPdf()` receives bytes, a file, a URL or a RentnerPDF document. A URL is loaded with the browser's `fetch()`.
2. A dedicated worker loads the WebAssembly module and opens the PDF. For a protected PDF it checks the password and decrypts the file in memory.
3. The worker draws one page at a time and returns its pixels, text, links and form fields.
4. The page shows the pixels on a canvas and places text, links and form controls above it.
5. Closing the viewer stops the worker. So does canceling an operation, unless it ends within 25 milliseconds, because a new worker has to open the PDF again.

A RentnerPDF document is laid out in the worker and drawn from its display list, without creating a PDF first. Only its download, an export of selected pages and merging need the PDF writer. The worker then loads the engine of the render worker, which returns the new file.

## Design decisions

- **One engine for every platform.** Native and WebAssembly builds share the code, and tests compare their output. A document looks the same on a server and in a browser. Browsers download a build that is optimized for size. Its worker loads the word dictionaries for Thai, Lao, Khmer and Myanmar only when a text needs them, and then renders again.
- **The IR is the contract.** TypeScript types are generated from the Rust types, and CI fails when they differ. See [IR versioning](usage.md#ir-versioning).
- **The display list separates layout from output.** The PDF writer, the viewer and the live preview draw the same positioned operations.
- **The engine has no access to the outside.** It receives bytes and returns bytes. The TypeScript package gets assets as bytes or loads them from places that the application names: files in `file()`, files and URLs in `fonts`, and theme files. Its bundled fonts come from the package. Everything else from disk or network, and time, is the application's responsibility.
- **State belongs to an engine.** Fonts, limits and caches are part of the engine object. Caches have a size limit and never change the output.
- **Equal input gives equal output.** The tests compare repeated renders, thread counts and platforms.

## Building and releasing

`bun run build` compiles the TypeScript package and the native engine, and `bun run build:wasm` the WebAssembly modules. The `Platforms` workflow builds six native addons and the WebAssembly modules on GitHub-hosted runners and tests the packages with several package managers and runtimes. A published GitHub release starts the npm workflow, which publishes through OIDC after a manual approval and attaches signed provenance. The [automation guide](../.github/AUTOMATION.md) describes each workflow.
