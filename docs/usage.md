# Usage guide

How to build PDFs with RentnerPDF from TypeScript and React. Coming from another library? Read the guide for [React-PDF](migrating-from-react-pdf.md), [pdfmake](migrating-from-pdfmake.md) or [PDFKit](migrating-from-pdfkit.md) next to this one. Framework setups (Node.js, Bun, TanStack Start, Next.js) are in the [recipes](recipes/README.md).

> [!IMPORTANT]
> RentnerPDF `1.0.0` establishes the stable TypeScript API and [IR v1 contract](#ir-versioning).

> [!NOTE]
> The previews and downloads in the browser, the render worker and the APIs that write e-invoices are still [experimental](#experimental-apis). They become stable in v1.6.0 if no incompatible change follows after v1.5.0.

Every TypeScript example in this guide is a region of a file in [`web/src/tests/docs/`](../web/src/tests/docs/), type-checked and rendered by `bun test`.

## Contents

- [Install](#install)
- [Compatibility](#compatibility): runtimes, platforms, frameworks and what CI checks
- [Experimental APIs](#experimental-apis): what may still change, and until when
- [IR versioning](#ir-versioning)
- [Quick start](#quick-start)
- [Authoring paths](#authoring-paths): own JSX runtime, React, factories
- [Engine](#engine): one setup for all renders, options, backends, cancellation, progress, batches, streams, HTTP responses, fonts at run time, closing
- [Components](#components): document, pages, boxes, text, page flow, columns, lists
- [Styling](#styling): `className`, `style`, space and lines between children, underlines, alignment, invisible boxes, opacity, gradients, shadows, transforms, themes, editor support
- [Tables](#tables): element tables, data tables and one line between cells
- [Page templates and placeholders](#page-templates-and-placeholders): headers, footers, page numbers, letterheads, [watermarks](#watermarks), [tables of contents](#tables-of-contents-and-page-references)
- [Images, SVG, links and bookmarks](#images-svg-links-and-bookmarks): pictures, drawings, [QR codes](#qr-codes), destinations, [notes](#notes)
- [Languages, scripts and typography](#languages-scripts-and-typography): fonts, right-to-left, white space, word breaking, truncated text, hyphenation, justification
- [PDF/A and attachments](#pdfa-and-attachments): archiving, attachments, XMP metadata
- [E-invoices](#e-invoices): what is supported, writing, reading, validation and reports
- [Forms and signatures](#forms-and-signatures): fields to fill in, signatures
- [Export pages of a PDF](#export-pages-of-a-pdf): selection, order and rotation
- [Merge PDFs](#merge-pdfs): order, page selections, forms and bookmarks
- [Password and permissions](#password-and-permissions): encrypted PDFs
- [Accessibility](#accessibility): tagged PDF and PDF/UA-1
- [Browser preview](#browser-preview): [live preview](#live-preview) while editing, [PDF viewer](#pdf-viewer), [PDF files and download buttons](#pdf-files-in-the-page) from a Web Worker, [browser assets](#browser-assets)
- [Errors, warnings and diagnostics](#errors-warnings-and-diagnostics): error codes, [setup mistakes](#setup-mistakes), warnings, strict mode, [the boxes of the layout](#see-the-boxes-of-the-layout)
- [Limits](#limits): resource limits and what is not supported yet
- [Performance](#performance)
- [Playground](#playground)
- [Local documentation for tools](#local-documentation-for-tools): `@rentnerkev/pdf/ai` for AI agents and scripts

## Install

Requirements: Node.js 22.14+ or Bun 1.4+. TypeScript consumers need [TypeScript 5.7 or later](https://www.typescriptlang.org/docs/handbook/release-notes/typescript-5-7.html#typedarrays-are-now-generic) for typed-array generics such as `Uint8Array<ArrayBuffer>` in the public declarations. The `@rentnerkev/pdf/react` entry requires React 19. See [Compatibility](#compatibility) for the CI matrix.

Install the published package with `npm install @rentnerkev/pdf` (or `bun add @rentnerkev/pdf`). The main package includes WebAssembly. The package manager also installs the matching optional native package on Windows or Linux x64 and ARM64, with separate glibc and musl targets on Linux. Use Bun 1.4.4 or newer to filter by libc during a Bun install.

`backend: 'auto'` uses WebAssembly when the matching addon is unavailable, including on macOS or after `npm install --omit=optional @rentnerkev/pdf`. `backend: 'native'` reports which binding it could not load. In Docker, install dependencies in the target image for its architecture and libc. For an Alpine image with Bun, use the musl build of Bun.

If your `bunfig.toml` holds back new versions with `minimumReleaseAge`, exclude each engine package by its name. Bun knows no wildcards there: with `@rentnerkev/pdf-*`, it leaves out the native engine of a new version without an error, and WebAssembly renders your PDFs.

```toml
[install]
minimumReleaseAge = 86400
minimumReleaseAgeExcludes = [
    "@rentnerkev/pdf",
    "@rentnerkev/pdf-linux-arm64-gnu",
    "@rentnerkev/pdf-linux-arm64-musl",
    "@rentnerkev/pdf-linux-x64-gnu",
    "@rentnerkev/pdf-linux-x64-musl",
    "@rentnerkev/pdf-win32-arm64-msvc",
    "@rentnerkev/pdf-win32-x64-msvc",
]
```

For a source checkout, install the [development requirements](../README.md#development) and build the engines you need.

```sh
bun install --frozen-lockfile
bun run build:native     # native engine on supported Windows and Linux hosts
bun run build:wasm       # WebAssembly engine, including on macOS
bun run pack:packages    # TypeScript build and tarballs for the available engines
```

Install the main tarball and, for native rendering, the matching platform tarball of the same version from `packages/tarballs/`.

```sh
npm install ./rentnerkev-pdf-<version>.tgz ./rentnerkev-pdf-linux-x64-gnu-<version>.tgz
```

The release matrix supplies all six platform tarballs. `bun run pack:consumer` tests a root-only installation from a local registry serving the packed files. `createEngine()` checks that the selected engine can read the IR version the TypeScript API writes.

## Compatibility

What runs where and what the repository's CI checks for it, on every pull request that touches the code (`ci.yml`, `platforms.yml`, `rendering.yml`, `standards.yml`). "Locally" means checked by hand for a recipe, not in CI.

### Runtimes

| Runtime             | Engine                                                            | Status                                                                                                       | Checked in CI                                                                                                                                                                                                                                                                                                                                       |
| ------------------- | ----------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Node.js 22.14+      | Native; WebAssembly when the native binary cannot load            | Supported                                                                                                    | Node.js 26: installs of the packed `@rentnerkev/pdf` on all six native targets, a separate WebAssembly render with the same package, the React smoke test, the TanStack Start `node-server` output. Node.js 22 and 26 do not run in CI                                                                                                              |
| Bun 1.4+            | Native; WebAssembly when the native binary cannot load            | Supported                                                                                                    | Bun 1.5.0: the whole test suite (Linux x64), installs on glibc Linux, musl Linux and Windows (x64, arm64), the TanStack Start `bun` output and `vite dev`.                                                                                                                                                                                          |
| Browsers            | WebAssembly in a Web Worker                                       | Preview helpers; the Vite plugin or Next.js serves the engine files ([details](#browser-assets))             | Chromium and Firefox (Playwright 1.66.1) on Linux run a Vite production build with the packed `@rentnerkev/pdf`: the worker engine, cancellation, `close()`, failing workers, `usePdf()` and `<PdfPreview>`, without cross-origin isolation. The worker protocol is also tested over a `MessageChannel` and in a Bun `Worker`. Safari is not tested |
| Deno 2.9+           | Native; WebAssembly when the native binary cannot load            | Supported from `node_modules`: `deno run --allow-read --allow-env`, plus `--allow-ffi` for the native engine | Deno 2.9.8 on Linux x64: installs with npm, pnpm, Yarn and Bun, the native and the WebAssembly smoke test including the worker protocol over a `MessageChannel`. `npm:` imports without `node_modules` are not tested                                                                                                                               |
| Cloudflare Workers  | WebAssembly, bundled into the Worker (`workerd` export condition) | Supported with Wrangler; fonts passed as Data modules ([recipe](recipes/cloudflare-workers.md))              | Wrangler 4.177.0 on Linux x64: the bundle of `wrangler deploy --dry-run` and its compressed size, a two-page invoice rendered by `wrangler dev` in local workerd. Not deployed to Cloudflare                                                                                                                                                        |
| Other edge runtimes | –                                                                 | Not tested                                                                                                   | –                                                                                                                                                                                                                                                                                                                                                   |

### Platforms

| Engine             | Built in CI on                                     | Installed and loaded in CI on          | Package managers in CI |
| ------------------ | -------------------------------------------------- | -------------------------------------- | ---------------------- |
| `win32-x64-msvc`   | `windows-latest`                                   | `windows-latest`                       | npm, pnpm, Yarn, Bun   |
| `win32-arm64-msvc` | `windows-latest` (cross-compiled)                  | `windows-11-arm`                       | npm, pnpm, Yarn, Bun   |
| `linux-x64-gnu`    | `ubuntu-latest`, glibc 2.17 floor                  | `ubuntu-latest`                        | npm, pnpm, Yarn, Bun   |
| `linux-arm64-gnu`  | `ubuntu-latest` (cross-compiled), glibc 2.17 floor | `ubuntu-24.04-arm`                     | npm, pnpm, Yarn, Bun   |
| `linux-x64-musl`   | `ubuntu-latest` (cargo-zigbuild)                   | `node:26-alpine` container             | npm, pnpm (Node.js)    |
| `linux-arm64-musl` | `ubuntu-latest` (cargo-zigbuild)                   | `node:26-alpine` on `ubuntu-24.04-arm` | npm, pnpm (Node.js)    |
| WebAssembly        | `ubuntu-latest`                                    | `ubuntu-latest`, rendering a PDF       | npm, pnpm, Yarn, Bun   |

- **macOS** uses the bundled WebAssembly engine with `backend: 'auto'`. The project has no macOS CI job.
- **Rendering:** each native consumer job renders a smoke PDF on its target platform. The Rust snapshot, visual and determinism suites run on Linux x64 and Windows x64, whose corpus PDFs must be byte-identical. The TanStack Start check renders its PDF route on both. Parity tests check that the WebAssembly engine renders the corpus to the same bytes as the native one.
- **Output:** the corpus with its letterheads and a letterhead sample with every drawing feature the native engine redraws pass veraPDF 1.30.4 in every supported PDF/A level and in PDF/UA-1; under PDF/A-1 the engine refuses the documents that use transparency. The [ZUGFeRD recipe](recipes/zugferd.md)'s invoice on stationery passes Mustang 2.26.0 (Linux). PDF viewers are not checked automatically.
- **Package managers:** pnpm 12 and Yarn 4 in CI.

### Frameworks and libraries

| Framework or library                                   | Setup                                                                           | Checked                                                                                                                                                                                                                                                                                                                                                                                                                                                                                    |
| ------------------------------------------------------ | ------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| React 19 (`@rentnerkev/pdf/react`)                     | Optional peer dependency                                                        | CI: React 19.0.0, the latest release and the canary channel, each with React's development and production builds, in Bun and in a Node.js 26 smoke test                                                                                                                                                                                                                                                                                                                                    |
| TanStack Start (Vite, Nitro)                           | `rentnerPdf()` from `@rentnerkev/pdf/vite`                                      | CI on Linux x64 and Windows x64 with TanStack Start 1.170.3, Vite 8.4.6 and Nitro 3.0.26122300: builds with the `node-server` and `bun` presets run away from the project and answer the PDF route, the client bundle holds no engine code, `vite dev` renders. The [example](../examples/tanstack-start/README.md) runs in Chromium and Firefox on Linux x64: `PdfViewer` and the live preview with pages from a server route and from a Web Worker ([recipe](recipes/tanstack-start.md)) |
| Vite 8 with React, browser preview                     | `rentnerPdf()`, which also serves the engine files ([details](#browser-assets)) | CI on Linux x64 with Vite 8.4.6 and React 19.3.1: the plugin rejects `renderToPdf()`, `createEngine()` and `/node` on client pages and passes the preview helpers; the production build and `vite dev` load the engine files in Chromium and Firefox, also under another `base`                                                                                                                                                                                                            |
| Other Vite and Nitro apps                              | `rentnerPdf()`                                                                  | The plugin's unit tests, the TanStack Start check and the Vite preview check                                                                                                                                                                                                                                                                                                                                                                                                               |
| Next.js 16                                             | `serverExternalPackages: ['@rentnerkev/pdf']`                                   | CI on Linux x64 with Next.js 16.5.3 (Turbopack): `output: 'standalone'` run away from the project, an App Router route (own JSX runtime) and a Pages Router API route (React hooks) on native and WebAssembly, with the matching platform package traced. The [example](../examples/nextjs/README.md) runs in Chromium and Firefox: `PdfViewer` and the live preview with pages from the server and from a Web Worker ([recipe](recipes/nextjs.md))                                        |
| `node:http`, Express 5, Fastify 5, Hono 4, `Bun.serve` | None                                                                            | Locally: Windows, Node.js 25 and Bun 1.4.5 ([recipe](recipes/node-and-bun.md))                                                                                                                                                                                                                                                                                                                                                                                                             |
| Tailwind CSS 4, `clsx`, `tailwind-merge` 3             | [Editor support](#editor-support)                                               | CI: the [support matrix](tailwind-support.md) covers every class of Tailwind CSS 4.3.5; theme reading and `tailwind-merge` 3.7.3 in the test suite                                                                                                                                                                                                                                                                                                                                         |
| Wrangler (Cloudflare Workers)                          | Fonts as Data modules, `defaultFont: false`                                     | CI on Linux x64 with Wrangler 4.177.0: the `workerd` entry bundles the WebAssembly engine, the Worker renders in local workerd ([recipe](recipes/cloudflare-workers.md))                                                                                                                                                                                                                                                                                                                   |
| Next.js' edge runtime, Nitro's edge presets            | –                                                                               | Not tested                                                                                                                                                                                                                                                                                                                                                                                                                                                                                 |

## Experimental APIs

Everything in this guide is stable, so SemVer applies to it in 1.x, except for these experimental APIs, which a minor release may still change:

| Experimental        | What it covers                                                                                                                                                                                                                    |
| ------------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Previews, downloads | `usePdf()`, `<PdfPreview>`, `<PdfDownload>`, `previewResponse()`, `renderPreview()` and `renderToPreview()`                                                                                                                       |
| Render worker       | `createWorkerEngine()` with the engine that it returns, `serveRenderWorker()` and their protocol (`rentnerpdf-worker/1`)                                                                                                          |
| Written e-invoices  | `createInvoice()`, `createCreditNote()`, `createCorrection()`, `validateInvoice()`, `invoiceToXml()`, `loadInvoiceValidation()`, `eInvoice` on `Document`, `<InvoiceDocument>` and the other invoice components, with their types |

**They become stable in v1.6.0 if no incompatible change follows after v1.5.0.**

- **Incompatible** is what makes code fail or do something else that worked before: a name or a property that is gone, a value that is no longer accepted, or another meaning.
- **Additions do not count**, such as a new option, property, field or message of the worker.
- Each row of the table counts on its own. After an incompatible change, its APIs stay experimental in that release and become stable in the next minor release without one.
- The checks of these APIs in CI, in Chromium and Firefox and with the official validators, have to pass on `main`, and no open issue may ask for an incompatible change.

The changelog names every incompatible change of an experimental API.

## IR versioning

TypeScript and the native and WebAssembly engines use IR version `1`. The `v` field is required and must be a non-negative integer. Engines report an unsupported version as `INVALID_DOCUMENT` at `v` before inspecting other fields. `createEngine()` checks the binding's IR version before rendering.

Within a version, unknown fields, node kinds and closed enum values are `INVALID_DOCUMENT` errors. Open sets such as Tailwind classes and CSS values use the documented warnings. Writers omit unset fields. IR v1 accepts `null` only for `header`, `footer` and `letterhead` on page variants, where it clears an inherited region.

Minor releases can add optional fields or values while preserving the decoding and output of documents that use existing features. Producers that use a new field or value need an engine that understands it. Removing or renaming fields, changing defaults or units, or changing the asset or channel layout requires a new major IR version. A field or value slated for removal is documented and deprecated for at least one minor release first.

Numbers are finite JSON numbers and integers stay within the JavaScript safe-integer range. Asset indices and columnar channel encodings belong to the IR version. React's markup and the Web Worker message protocol have their own compatibility rules.

## Quick start

Add these compiler options to your project's `tsconfig.json` for the examples that import JSX components from `@rentnerkev/pdf`.

```json
{
    "compilerOptions": {
        "jsx": "react-jsx",
        "jsxImportSource": "@rentnerkev/pdf"
    }
}
```

Save the example as `invoice.tsx`. Run it directly with Bun or use the [Node.js compilation setup](recipes/node-and-bun.md#nodejs).

<!-- snippet: web/src/tests/docs/usage/quick-start.tsx#quick-start -->

```tsx
import { writeFile } from 'node:fs/promises'
import { Document, Page, render, Text, View } from '@rentnerkev/pdf'

function Invoice({ number, total }: { number: string; total: string }) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <View className="mb-8 flex justify-between">
                    <Text role="h1" className="text-2xl font-bold">
                        Invoice {number}
                    </Text>
                    <Text className="text-gray-500">Muster GmbH</Text>
                </View>
                <Text>Total: {total}</Text>
            </Page>
        </Document>
    )
}

const pdf = await render(<Invoice number="2026-001" total="1.234,56 €" />)
await writeFile('invoice.pdf', pdf)
```

Text sizes, spacing and colors are Tailwind CSS v4 utilities; `p-page` is RentnerPDF's 20 mm page padding token. The bundled Noto Sans family is the default font.

## Authoring paths

| Path                                                   | Use it for                                                     | Imports                                                 |
| ------------------------------------------------------ | -------------------------------------------------------------- | ------------------------------------------------------- |
| Own JSX runtime (`jsxImportSource: '@rentnerkev/pdf'`) | Node.js/Bun services without React; fastest, zero dependencies | `@rentnerkev/pdf`                                       |
| React (`@rentnerkev/pdf/react`)                        | React projects: hooks, context, `use()`, the app's JSX setup   | `@rentnerkev/pdf/react` + engine from `@rentnerkev/pdf` |
| Factories (`document()`, `page()`, `view()`, …)        | Generated documents, tools, tests; what both JSX paths build   | `@rentnerkev/pdf`                                       |

Both JSX paths use the same component names and render byte-identical PDFs from equivalent documents. When you switch paths, update the import and select its JSX runtime in your project configuration.

### Own JSX runtime

Apply the [quick-start compiler options](#quick-start) to the TypeScript project that builds your PDF components. In a workspace with a separate PDF service or library, set them in that project. Components in a React app use the app's JSX configuration and the `@rentnerkev/pdf/react` entry.

- Components run inside `render()`, so they may be `async` and load their data.
- `createContext()`/`useContext()` work like React's; in an `async` component, read context before the first `await`.
- The development runtime (`"jsx": "react-jsxdev"`, Bun's default) records where each element was written; errors and warnings then name the file and line.
- `Fragment`, keys (accepted and ignored) and components returning strings or numbers inside `Text` work as in React. Hooks other than `useContext` do not exist here: use React for them.

### React

<!-- snippet: web/src/tests/docs/usage/react.tsx#render -->

```tsx
import { createContext, use, useContext } from 'react'
import { createEngine, numberFormat, type TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Footer,
    Page,
    PageNumber,
    pdfResponse,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'

interface Item {
    readonly name: string
    readonly cents: number
}

interface InvoiceData {
    readonly number: string
    readonly items: readonly Item[]
}

const engine = await createEngine()
const Accent = createContext('text-teal-700')

const columns = [
    { key: 'name', header: 'Item', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: numberFormat('de-DE', 'EUR'),
    },
] satisfies TableColumn<Item>[]

function Invoice({ invoice }: { invoice: Promise<InvoiceData> }) {
    const data = use(invoice) // the render waits for the data
    const accent = useContext(Accent)
    return (
        <Document title={`Invoice ${data.number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <Text role="h1" className={`mb-6 text-2xl ${accent}`}>
                    Invoice {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    cellClassName="px-2 py-1"
                    headerClassName="border-b font-bold"
                    totals={{ label: 'Total', className: 'font-bold' }}
                />
                <Footer className="mt-[6mm] text-right text-xs">
                    <Text>
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                </Footer>
            </Page>
        </Document>
    )
}

// In a route handler or server function:
export async function answer(request: Request, id: string): Promise<Response> {
    return pdfResponse(request, <Invoice invoice={loadInvoice(id)} />, {
        engine,
        filename: `${id}.pdf`,
        timeoutMs: 10_000,
    })
}
```

- Keep the project's JSX setup; `react` and `react-dom` 19 are optional peer dependencies.
- Load data with `use()` (inside or outside `<Suspense>`), not with `async` components. Every error React reports fails the render, also inside `<Suspense>`, with React's `componentStack`. `timeoutMs` and `signal` abort a render that takes too long (`ABORTED`), React and the engine alike.
- `renderToPdfDetailed()` returns page count, warnings and wrap diagnostics like `engine.renderDetailed()`. Without `engine`, the engine of `render()` is used, with the options of [`configurePdf()`](#one-setup-for-all-renders).
- Run servers with `NODE_ENV=production`: React's development build is about five times slower on element-heavy documents.
- Effects never run and state keeps its initial value: a document is rendered once.

### Factories

<!-- snippet: web/src/tests/docs/usage/factories.tsx#factories -->

```tsx
import {
    document,
    page,
    pageNumber,
    render,
    table,
    text,
    totalPages,
    view,
} from '@rentnerkev/pdf'

const report = document({ title: 'Report', lang: 'en' }, [
    page(
        {
            size: 'A4',
            className: 'p-page',
            footer: text({ className: 'text-xs text-right' }, [
                'Page ',
                pageNumber(),
                ' of ',
                totalPages(),
            ]),
        },
        [
            text({ role: 'h1', className: 'text-2xl font-bold' }, 'Report'),
            view({ className: 'mt-4 flex gap-4' }, [
                text({ className: 'flex-1' }, 'Left column'),
                text({ className: 'flex-1' }, 'Right column'),
            ]),
            table({
                data: [{ month: 'January', cents: 125_000 }],
                columns: [
                    { key: 'month', header: 'Month', width: '1fr' },
                    {
                        key: 'cents',
                        header: 'Revenue',
                        format: { minorUnits: 2 },
                    },
                ],
            }),
        ],
    ),
])

const pdf = await render(report)
```

`renderToIr()` turns JSX into the same data, for logging and snapshot tests:

<!-- snippet: web/src/tests/docs/usage/factories.tsx#ir -->

```tsx
import { Document, Page, renderToIr, Text } from '@rentnerkev/pdf'

const ir = await renderToIr(
    <Document title="Snapshot">
        <Page>
            <Text>Hello</Text>
        </Page>
    </Document>,
)
// ir.pages[0].children[0] is { t: 'text', text: 'Hello' }
```

## Engine

### One setup for all renders

`render()`, `renderToPdf()`, `pdfResponse()` and the other functions of the package share one engine, which starts with the first render. `configurePdf()` gives it your fonts, theme and limits. Put the call into a file of its own, for example `pdf.config.ts`:

<!-- snippet: web/src/tests/docs/usage/configure/pdf.config.ts#config -->

```ts
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({
    fonts: ['fonts/Brand-Regular.ttf', 'fonts/Brand-Bold.ttf'],
    theme: { '--color-brand': '#0f766e' },
})
```

Import this file where you render, and leave the options out everywhere else:

<!-- snippet: web/src/tests/docs/usage/configure/route.tsx#route -->

```tsx
import './pdf.config.ts'
import { pdfResponse } from '@rentnerkev/pdf'

export function GET(request: Request): Promise<Response> {
    return pdfResponse(request, <Invoice number="RE-1001" />)
}
```

- **Fonts:** a path starts at the working directory of your server, and an `https:` URL is fetched. Both are read with the first render. If a file is missing, the render fails and names it, and the next render tries again. Bytes and `data:` URLs work as well.
- **Options:** `configurePdf()` takes the [options of `createEngine()`](#your-own-engine) and [`browser`](#own-fonts-in-the-browser). It also takes a function that returns them, for example to read a theme from a file; it can be `async` and runs with the first render. A name that is no option, such as `font` instead of `fonts`, fails at once.
- **Where to import it:** in every file that renders, or once where your server starts. The file runs only once, however many files import it.
- **What it applies to:** every function that renders or reads a PDF without an `engine`, also from `@rentnerkev/pdf/react`, on Node.js, Bun and [Cloudflare Workers](recipes/cloudflare-workers.md). In the browser, it sets up the worker of `usePdf()`, `<PdfPreview document>` and `<PdfDownload>`. An `engine` that you pass wins.
- **Mistakes in the theme** go to `onWarning`, or to the console during development.
- **Changes:** another call replaces all options, for the renders that start afterwards.
- **Server and browser** can share the file. A page cannot read the disk of your server, so [`browser`](#own-fonts-in-the-browser) names its fonts.

### Your own engine

Create an engine yourself if you need several with different options, [add fonts later](#fonts-later-and-closing), render [many documents](#many-documents) or close it. Its methods render with it, and the functions take it as `engine`. `configurePdf()` does not change it.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#create -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

// Create the engine once (at startup) and reuse it for every render: it
// keeps fonts, parsed classes and decoded images between renders.
export const engine = await createEngine({
    fonts: ['fonts/Brand-Regular.ttf', 'fonts/Brand-Bold.ttf'],
    theme: { '--color-brand': '#0f766e' },
    strict: process.env.NODE_ENV === 'development',
})
```

| Option                | Default  | Meaning                                                                                                                                                                                                                           |
| --------------------- | -------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `fonts`               | `[]`     | TrueType/OpenType/WOFF2/WOFF files: a path, a URL, bytes or a base64 `data:` URL. The first font's family is the default; every font is a fallback for missing characters; [`registerFont()`](#fonts-later-and-closing) adds more |
| `defaultFont`         | `true`   | Registers the bundled Noto Sans (Regular, Bold, Italic, Bold Italic; Latin, Greek, Cyrillic)                                                                                                                                      |
| `theme`               | –        | App design tokens: `themeFromCss()`/`themeFromCssFile()` results, `{ '--token': value }` overrides, or a list ([themes](#themes))                                                                                                 |
| `rootFontSize`        | `16`     | CSS pixels per `rem`: `p-4` = 1 rem = 12 pt                                                                                                                                                                                       |
| `onWarning`           | –        | Receives the warnings of every render ([warnings](#warnings))                                                                                                                                                                     |
| `strict`              | `false`  | Class and value warnings become `UNSUPPORTED_CLASS` errors ([strict mode](#strict-mode))                                                                                                                                          |
| `debugLayout`         | –        | Draws the [boxes of the layout](#see-the-boxes-of-the-layout) over the pages                                                                                                                                                      |
| `cache.imageBytesMax` | 64 MiB   | Cache of decoded images, SVGs and letterhead PDFs, found by content; `0` disables it                                                                                                                                              |
| `cache.shapedRunsMax` | 16,384   | Cache of shaped text runs (labels, cells, short lines) from their second occurrence; `0` disables it                                                                                                                              |
| `threads`             | `'auto'` | Native: documents rendering at once and the pool that shapes a document's paragraphs; one per core. WebAssembly has one                                                                                                           |
| `limits`              | –        | Overrides of the [limits](#limits) for untrusted input, or `'unlimited'` for trusted batch jobs                                                                                                                                   |
| `backend`             | `'auto'` | `'native'`, `'wasm'`, or `'auto'`: native where the addon loads, else WebAssembly with a one-time console hint                                                                                                                    |
| `wasmModule`          | –        | The `.wasm` module (bytes, URL or `WebAssembly.Module`) for runtimes that cannot read it next to the package, such as Workers; Node.js and Bun read a `file:` URL from disk                                                       |
| `assetBaseUrl`        | –        | Browsers without the Vite plugin or Next.js: the URL of a directory with copies of the package's `dist/wasm/pkg/` and `dist/fonts/`, such as `'/rentnerpdf/'` ([browser assets](#browser-assets))                                 |

Caches and threads never change the output: every thread count and cache state renders the same bytes.

The native engine also keeps up to 16 MiB of memory from finished renders, so that the next large PDF does not have to request it from the operating system again. It frees what 256 renders in a row did not need, and [`close()`](#fonts-later-and-closing) frees everything.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#options -->

```tsx
// A service that renders documents from untrusted input: four threads,
// tighter limits and a larger cache of shaped text.
export const service = await createEngine({
    threads: 4,
    cache: { shapedRunsMax: 50_000 },
    limits: { maxPages: 500, maxImagePixels: 25_000_000 },
})

// Trusted batch jobs can lift every limit.
export const batchJobs = await createEngine({ limits: 'unlimited' })
```

Render methods take a JSX element or a factory document:

<!-- snippet: web/src/tests/docs/usage/engine.tsx#render -->

```tsx
import { Document, Page, Text } from '@rentnerkev/pdf'

const letter = (
    <Document title="Letter">
        <Page size="A4" className="p-page">
            <Text className="text-brand">Dear Ms Musterfrau,</Text>
        </Page>
    </Document>
)

// Off the event loop on the native backend.
const pdf: Uint8Array = await engine.render(letter)

// Page count, warnings and wrap diagnostics as well.
const { pageCount, warnings, diagnostics } = await engine.renderDetailed(letter)

// On the calling thread; components must be synchronous.
const sameBytes: Uint8Array = engine.renderSync(letter)
```

`render(element)`, `renderDetailed()` and `renderToStream()` from `@rentnerkev/pdf` do the same with the engine of [`configurePdf()`](#one-setup-for-all-renders). Without a configuration, it has the bundled fonts and the default options.

**Backends.** Both render the same input to the same bytes, except letterheads in documents with a `standard`: only the native engine draws them ([PDF/A](#pdfa-and-attachments)), the WebAssembly engine fails with `UNSUPPORTED_LETTERHEAD`. The native engine renders on its own threads, off the event loop: at most `threads` documents at once, further renders wait in order (`engine.stats().rendersQueued`). The WebAssembly engine renders on the calling thread: `render()` returns a promise but blocks the thread while it works. If its module crashes, the call rejects with `INTERNAL` (a bug in RentnerPDF) and the engine starts the module again for the next call; it registers the same font buffers again, so leave them unchanged.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#backend -->

```tsx
const wasm = await createEngine({ backend: 'wasm' })
const backend = wasm.backend // 'wasm'; 'auto' gives 'native' where the addon loads
const version = wasm.version // the engine's version, the same as the package's
```

`engine.version` is the version of the native or WebAssembly engine used to render. Both engines bundled in the npm release carry the version of `@rentnerkev/pdf`.

### Cancellation

Every render takes a `signal`. An aborted signal rejects the render with `ABORTED` (the signal's reason as `cause`) at once; the native engine stops working on the document at its next page or paragraph, and a render still waiting for a thread never starts. A WebAssembly render blocks its thread, so only a signal that aborted before it started stops it.

The signal covers the components too, with the own JSX runtime and the factories alike: no component runs after the abort, and the render does not wait for async components that are still loading. Their results are discarded; a component's own work, such as a `fetch`, stops only when you pass it the signal as well. `renderToIr(element, { signal })` stops the same way. `renderToPdf()` passes its `signal` and `timeoutMs` to React's render.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#cancel -->

```tsx
import { RentnerPdfError } from '@rentnerkev/pdf'

// The client went away: the render rejects with ABORTED at once, and the
// native engine stops at its next page or paragraph.
const controller = new AbortController()
const rendering = engine.render(letter, { signal: controller.signal })
controller.abort()
let cancelled = ''
try {
    await rendering
} catch (error) {
    if (error instanceof RentnerPdfError) cancelled = error.code // 'ABORTED'
}

// A time limit for one render.
const inTime = await engine.render(letter, {
    signal: AbortSignal.timeout(10_000),
})
```

### Progress

`onProgress` receives where a render is, for a progress bar or a toast that says "45 %" or "page 4 of 134". `render()`, `renderDetailed()`, `renderPreview()`, `renderToStream()`, `renderToPdf()` and its siblings, and the worker engine take it; `renderMany()` takes one for the whole batch and adds each document's `index`. Each update is a frozen `RenderProgress`:

| Field      | Meaning                                                                                                                                                                                          |
| ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| `stage`    | `read` (the document and its images), `layout` (styles, text, line and page breaks), `write` (drawing the pages), `finish` (embedding fonts and images, writing the file), `done`                |
| `page`     | Pages laid out while the pages break (`layout`), pages written (`write`), all pages (`finish`, `done`)                                                                                           |
| `pages`    | The page count, known from `write` on                                                                                                                                                            |
| `fraction` | An estimate from 0 to 1 that never decreases and is 1 when `done`: each stage has a fixed share, measured on a 5,000-page report, and within a stage the shaped text and the written pages count |

Progress starts when the engine works on the document; evaluating the components comes before. Updates come at most every 100 ms and with each new stage, so even a 5,000-page document does not flood the event loop: a 4,400-page report that takes 2.5 seconds on WebAssembly gets about 25 updates, and 0.8 seconds on the native engine about 7. A render that finishes within 100 ms, such as a few hundred pages on the native engine, reports only `done`. A render that succeeds always reports `done` before its promise settles; a failed or cancelled one stops reporting. If the callback throws, the render goes on without further updates and then rejects with that error; in `renderMany()`, only the document it was called for fails. The PDF is the same with and without `onProgress`, and `renderSync()` reports nothing.

`onProgress` is stable, but a minor release may add stages before `done`, estimate `fraction` in another way and report more or less often. Give labels for stages a fallback, as in the example below.

The native engine reports on the event loop while it renders on its threads. The WebAssembly engine blocks the thread it renders on: on the page, the updates arrive while the page cannot repaint, which suits logging in a script but not a progress bar. Render with `createWorkerEngine()` instead: the worker posts the updates and the page shows them while the worker renders. `usePdf()` keeps the latest update in `state.progress` while `status` is `rendering`.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#progress -->

```tsx
import type { RenderProgress } from '@rentnerkev/pdf'

// "45 %" or "Page 4 of 134" while a long report renders.
function progressLabel({ stage, page, pages, fraction }: RenderProgress) {
    return stage === 'write' && pages !== undefined
        ? `Page ${page} of ${pages}`
        : `${Math.round(fraction * 100)} %`
}

let shown = ''
const report = await engine.render(letter, {
    onProgress: (progress) => {
        shown = progressLabel(progress)
    },
})
// A render this short only reported its end: shown is '100 %'.
```

A toast with [`@rentnerkev/toasts`](https://www.npmjs.com/package/@rentnerkev/toasts) that follows a render in the browser: one persistent toast (`duration: 0`) that each update changes, and the result at the end.

<!-- not-checked: @rentnerkev/toasts is not a dependency of this repository -->

```tsx
import type { RenderProgress, WorkerEngine } from '@rentnerkev/pdf'
import { toast } from '@rentnerkev/toasts'

export async function downloadReport(engine: WorkerEngine, rows: Row[]) {
    const id = toast.info('Preparing the report…', {
        title: 'Report',
        duration: 0,
    })
    const show = ({ stage, page, pages, fraction }: RenderProgress) =>
        stage === 'write' && pages !== undefined
            ? `Page ${page} of ${pages}`
            : `${Math.round(fraction * 100)} %`
    try {
        const pdf = await engine.render(<Report rows={rows} />, {
            onProgress: (progress) => {
                toast.update(id, { content: show(progress) })
            },
        })
        toast.update(id, {
            type: 'success',
            title: 'Report ready',
            content: 'The PDF is downloading.',
            duration: 5000,
        })
        return pdf
    } catch (error) {
        toast.update(id, {
            type: 'error',
            title: 'Report failed',
            content: 'The PDF could not be created.',
            duration: 8000,
        })
        throw error
    }
}
```

### Many documents

`renderMany()` takes an array, a generator or an async iterable (a database cursor) of documents and yields each document's result in input order: `{ ok: true, index, pdf, pageCount, warnings, diagnostics }` or `{ ok: false, index, error }`. The `concurrency` limit counts documents being evaluated, rendered or waiting to be read. The batch advances the input when a slot is free. The default is twice the engine's thread count on native and one on WebAssembly. Limits apply to each document on its own. `stopOnError: true` ends the batch at the first failure instead; `signal` and breaking out of the loop cancel the documents in progress.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#many -->

```tsx
const names = ['Ms Musterfrau', 'Mr Mustermann', 'Dr Beispiel']

// Results arrive in input order as they are ready. The next document is
// read only when a slot is free, so a generator of 100,000 letters needs
// the memory of a few; a failed document does not end the batch.
let batchPages = 0
for await (const result of engine.renderMany(
    names.map((name) => (
        <Document title="Letter">
            <Page size="A4" className="p-page">
                <Text>Dear {name},</Text>
            </Page>
        </Document>
    )),
)) {
    if (result.ok)
        batchPages += result.pageCount // and store result.pdf
    else console.error(`letter ${result.index} failed`, result.error)
}
```

### Streams

`renderToStream()` returns the PDF as a `ReadableStream`, for example for the body of an HTTP response. The chunks together are the bytes that `render()` returns. Cancelling the stream cancels the render; servers such as `Bun.serve()` do that when a client closes the connection.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#stream -->

```tsx
import { pdfResponse } from '@rentnerkev/pdf'

// The PDF as a stream of chunks, for example as a response body.
export function download(): Response {
    return pdfResponse(engine.renderToStream(letter), {
        filename: 'letter.pdf',
        download: true,
    })
}
```

- **Errors:** a render that fails, or an engine that is closed, fails the stream and not the call. A response may have sent its status by then, and the client only sees a broken connection. Use `render()` where a failed render should answer with an error status.
- **Chunks:** each has a buffer of its own, so it can be transferred to a worker. The size of the chunks and when they arrive are not part of the stable API. Today the engine writes the whole document first and then hands it out in chunks of 64 KiB. A later version may stream pages while it renders the others; then an error can follow after some chunks.

### PDF responses

`pdfResponse()` returns the web `Response` that route handlers of TanStack Start, Next.js, Hono, Bun and Cloudflare Workers answer with. It comes from `@rentnerkev/pdf` and `@rentnerkev/pdf/react`, where it renders React elements like `renderToPdf()`.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#response -->

```tsx
// In a route handler of TanStack Start, Next.js, Hono, Bun or a Worker:
export function letterPdf(request: Request): Promise<Response> {
    return pdfResponse(request, letter, {
        engine,
        filename: 'Letter to Müller & Söhne.pdf',
        headers: { 'cache-control': 'no-store' },
    })
}
```

- **With a request**, it renders the document, and stops the render when the client leaves. Nobody reads that answer, so it is an empty one with the status 499 and no error for your log. A render that fails, or takes longer than `timeoutMs`, rejects before anything is sent, so the framework answers with its error page. Without `engine`, it uses the engine of `render()`; Cloudflare Workers need [`configurePdf()`](#one-setup-for-all-renders) with your fonts then.
- **With a finished PDF**, `pdfResponse(pdf, { filename })` takes its bytes or a stream. It cannot add a [password](#password-and-permissions) to it and fails with `encryption`.
- `filename` is any text: umlauts and emoji arrive, and characters that no file name can have, such as `/`, `"` and line breaks, become `_`. A very long name is shortened before its extension. The browser shows the PDF; `download: true` saves it as a file instead. Your own `headers` win over the ones that `pdfResponse()` sets, `content-type` and `content-disposition`.

### Fonts later, and closing

`engine.registerFont(font)` adds a font while the engine runs, as bytes or a `data:` URL. It takes no path, because such a font often comes from a user, who could then read files of your server. A render uses the fonts the engine has when its document reaches the engine (after its components are evaluated): renders already there keep their fonts, later ones use the new font. It works like a font appended to `fonts`, except that the default family never changes: a new family comes last in the fallback chain, a font of a family you registered before adds a face (a bold face, say) or [more characters](#fonts-and-fallback), and a font of the bundled Noto Sans family replaces it. Invalid fonts reject with `UNSUPPORTED_FONT`, oversized ones with `LIMIT_EXCEEDED`.

`engine.close()` releases the engine: its memory, caches and threads, or the WebAssembly instance. From the call on, every method rejects with `ENGINE_CLOSED`; renders still in progress are cancelled and reject with `ABORTED` (native ones stop at their next page or paragraph), and the promise resolves once they have stopped. Engines support `using` and `await using`; the worker engine of `createWorkerEngine()` has the same `registerFont()` and `close()`.

<!-- snippet: web/src/tests/docs/usage/engine.tsx#lifecycle -->

```tsx
import { readFile } from 'node:fs/promises'

// Fonts can come later, for example a font uploaded by a tenant: renders
// that reach the engine afterwards use it, renders already running keep
// their fonts, and documents that do not use it keep their bytes.
await engine.registerFont(await readFile('fonts/NotoSansHebrew-Regular.ttf'))
const greeting = await engine.renderDetailed(
    <Document title="Greeting" lang="he">
        <Page size="A4" className="p-page">
            <Text>שלום</Text>
        </Page>
    </Document>,
)

// close() releases the engine (memory, caches, threads, the WebAssembly
// instance): renders still running reject with ABORTED, later calls with
// ENGINE_CLOSED. `await using` closes it at the end of the scope.
let closedCode = ''
{
    await using scoped = await createEngine()
    await scoped.render(letter)
    await scoped.close()
    try {
        await scoped.render(letter)
    } catch (error) {
        if (error instanceof RentnerPdfError) closedCode = error.code // 'ENGINE_CLOSED'
    }
}
```

## Components

The same components exist in `@rentnerkev/pdf` (own runtime) and `@rentnerkev/pdf/react`. `Page`, `Header`, `Footer`, `View`, `Text`, `List`, `ListItem`, `Image`, `Svg`, `QrCode`, the form fields, `Table`, `Row`, `Cell`, `Link` and `Keep` take `className` and `style`.

| Component                                                                             | Props (besides `className`, `style`)                                                                                                                                                 | Children                                                 |
| ------------------------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | -------------------------------------------------------- |
| `Document`                                                                            | `title`, `author`, `subject`, `keywords`, `lang`, `dir`, `creator`, `creationDate`, `modificationDate`, `initialView`, `standard`, `tagged`, `attachments`, `facturX`, `debugLayout` | `Page`s                                                  |
| `Page`                                                                                | `size` ([sizes](#document-and-page)), `orientation`, `header`, `footer`, `first`, `odd`, `even`, `last`, `numbering`, `letterhead`, `mirrorMargins`                                  | content                                                  |
| `Header`, `Footer`                                                                    | `on` (`'first'`, `'last'`, `'odd'`, `'even'`) and the `View` props                                                                                                                   | content                                                  |
| `View`                                                                                | `id`, `bookmark`, `marker`, `role`, `alt`, `lang`, `dir`                                                                                                                             | content                                                  |
| `Text`                                                                                | `id`, `bookmark`, `marker`, `role` (`'h1'` … `'h6'` become bookmarks), `lang`, `dir`, `alt`                                                                                          | strings, numbers, inline `Text` and `Link`, placeholders |
| `List`                                                                                | `ordered`, `start` and the `View` props ([lists](#lists))                                                                                                                            | `ListItem`s                                              |
| `ListItem`                                                                            | the `View` props                                                                                                                                                                     | strings, numbers, inline `Text` and `Link`, content      |
| `Image`                                                                               | `src` (bytes or `data:` URL), `alt`, `role`, `id`, `bookmark`, `marker`                                                                                                              | –                                                        |
| `Svg`                                                                                 | `src` (markup, bytes or `data:` URL), `alt`, `role`, `id`, `bookmark`, `marker`                                                                                                      | –                                                        |
| `QrCode`                                                                              | `value`, `alt`, `errorCorrection` (`'L'`, `'M'`, `'Q'`, `'H'`), `quietZone`, `role`, `id`, `bookmark`, `marker` ([QR codes](#qr-codes))                                              | –                                                        |
| `TextField`, `CheckboxField`, `RadioField`, `SelectField`, `ListField`, `ButtonField` | see [Form fields](#form-fields)                                                                                                                                                      | only in a `ButtonField`                                  |
| `Table`, `Row`, `Cell`                                                                | see [Tables](#tables)                                                                                                                                                                | `Row`s, `Cell`s, content                                 |
| `Link`                                                                                | `href` or `src`; `View` props for block links                                                                                                                                        | content or inline text                                   |
| `Anchor`                                                                              | `id`, `bookmark`                                                                                                                                                                     | –                                                        |
| `PageBreak`                                                                           | –                                                                                                                                                                                    | –                                                        |
| `Keep`                                                                                | `withNext` and the `View` props                                                                                                                                                      | content                                                  |
| `Note`                                                                                | `title`, `color`, `date` ([notes](#notes))                                                                                                                                           | strings, numbers                                         |
| `PageNumber`, `TotalPages`, `Marker`                                                  | `format`; `scope` (`'document'`, `'section'`); `name`, `select`                                                                                                                      | –                                                        |

"Content" is `View`, `Text`, `List`, `Image`, `Svg`, `QrCode`, the [form fields](#form-fields), `Table`, `Link`, `Anchor`, `PageBreak`, `Keep` and `Note`. Text belongs inside `Text` (or a `Cell` or `ListItem`); white space between boxes is ignored.

`@rentnerkev/pdf` and `@rentnerkev/pdf/react` export the types used by the props, including `Style`, `StyleLength`, `PageSize`, `Orientation`, `PageNumbering`, `PageNumberFormat`, `NumberFormat`, `RunningTotals`, `TableTotals`, `Standard`, `FacturX`, `Relationship`, `Dir` and `TextAlign`. The main entry exports the factories' input types (`DocumentInput`, `PageInput`, `NodeInput`, …) and the generated document and node types under `ir`. Input lists are readonly, so a `readonly NodeInput[]` can be passed as `children`. The package writes the columnar wire fields internally (`Document.channel`, `TableNode.rows`, `TableColumn.text` and `TableColumn.values`).

### Document and Page

<!-- snippet: web/src/tests/docs/usage/components.tsx#document -->

```tsx
const pdf = await render(
    <Document
        title="Invoice 2026-001"
        author="Muster GmbH"
        subject="Invoice"
        keywords={['invoice', '2026']}
        lang="de-DE"
        creator="Billing 4.2"
        creationDate="2026-12-01"
    >
        {pages}
        <Page size="A4" className="p-page">
            {layout}
            {flow}
            {terms}
            {instructions}
            {paymentNote}
            {orderState}
        </Page>
    </Document>,
)
```

Without `creationDate` the PDF has no date, so the same input always gives the same bytes; with [`eInvoice`](#written-invoices) it has the issue date of the invoice. `modificationDate` is for a PDF that replaces an earlier one; without it, both dates are the same. The producer is always `RentnerPDF <version>`.

<!-- snippet: web/src/tests/docs/usage/components.tsx#page -->

```tsx
const pages = (
    <>
        <Page size="A4" className="p-page">
            <Text>A4 portrait with 20 mm padding (the p-page token)</Text>
        </Page>
        <Page size="A5" orientation="landscape" className="px-[15mm] py-[10mm]">
            <Text>A5 landscape</Text>
        </Page>
        <Page size={{ width: '100mm', height: '150mm' }} className="p-4">
            <Text>100 × 150 mm label</Text>
        </Page>
    </>
)
```

`size` is `'A0'` to `'A6'`, `'B4'`, `'B5'`, `'Letter'`, `'Legal'`, `'Tabloid'` or `{ width, height }`, whose edges take `mm`, `cm`, `in`, `pt` and `px`, or points as a number. The default is `'A4'`.

A `Page` is a template: its content flows onto as many pages as it needs. Page padding is the margin; its `<Header>` and `<Footer>` sit inside it ([templates](#page-templates-and-placeholders)).

### How the PDF opens

`initialView` on `Document` tells the reader how to open the PDF, like the tab "Initial View" in Adobe Acrobat. The user can change all of it afterwards:

<!-- snippet: web/src/tests/docs/usage/components.tsx#initial-view -->

```tsx
const manual = (
    <Document
        title="Manual"
        initialView={{
            zoom: 'page-width',
            layout: 'spread-after-cover',
            sidebar: 'outline',
        }}
    >
        <Page className="p-page">
            <Text role="h1">Getting started</Text>
        </Page>
        <Page className="p-page">
            <Text role="h1">Settings</Text>
        </Page>
    </Document>
)
```

A reader follows what it supports and ignores the rest:

| Property  | Value                                                                                                       | Chrome | Edge          | Firefox | [`<PdfViewer>`](#pdf-viewer)    |
| --------- | ----------------------------------------------------------------------------------------------------------- | ------ | ------------- | ------- | ------------------------------- |
| `page`    | The page to show, counted from 1 over the whole document                                                    | no     | yes           | no      | yes                             |
| `zoom`    | `'page'` or `'page-width'` to fit the page, or a factor from 0.1 to 64, where 1 is 100 %                    | no     | only a factor | no      | yes, from 0.25 to 4             |
| `layout`  | `'single'`, `'spread'` for two pages side by side, or `'spread-after-cover'`, whose first page stands alone | no     | no            | yes     | yes, but no page stands alone   |
| `scroll`  | `false` shows one page or spread at a time                                                                  | no     | no            | no      | no                              |
| `sidebar` | `'outline'` for the bookmarks, `'thumbnails'`, `'attachments'` or `'none'`                                  | no     | no            | yes     | yes, except for `'attachments'` |
| `print`   | `true` opens the print dialog                                                                               | yes    | yes           | yes     | no                              |

For a link to a certain page, use the address instead: browsers open `/manual.pdf#page=3&zoom=50` at that page and zoom.

- What is not set is up to the reader. Some readers remember how the user has left a PDF, and prefer that.
- A `page` that the document does not have fails with `INVALID_DOCUMENT`.
- `print` fails with `STANDARD_VIOLATION` in PDF/A, which does not allow it.
- [Exported](#export-pages-of-a-pdf) and [merged](#merge-pdfs) files keep the arrangement and the sidebar, those of the first file, but not the page, the zoom or the print dialog.
- `<PdfViewer initialView={false}>` opens every PDF the same way ([PDF viewer](#pdf-viewer)).

### View and Text

`View` is a block box; `flex` and `grid` classes make it a flex or grid container (CSS defaults: `flex` lays out in a row).

<!-- snippet: web/src/tests/docs/usage/components.tsx#view-text -->

```tsx
const layout = (
    <View className="grid grid-cols-[1fr_40mm] gap-4">
        <View className="flex flex-col gap-1">
            <Text role="h2" className="text-lg font-semibold">
                Muster GmbH
            </Text>
            <Text>Musterstraße 1, 12345 Musterstadt</Text>
        </View>
        <Text className="text-right">
            {3} items, due in {14} days
        </Text>
    </View>
)
```

### Inline text

Nest `Text` or `Link` inside a `Text` paragraph. Each run can set its font family, size, weight and style, text color, letter spacing, background color, [decoration](#lines-under-over-and-through-text), [white space](#white-space) and [a box around it](#labels-in-a-text) through `className` or typed `style`. The enclosing paragraph controls its width, alignment, line breaking rules and pagination. A link can wrap across lines with the rest of the paragraph.

Inline `Text` supports `role="span"` (the default), `"strong"`, `"em"` and `"code"` for tagged PDFs. Set the visual styles separately and use `lang` to mark a change in language. Keep block attributes such as `id`, `bookmark` and `dir` on the enclosing node. Import `Text` and `Link` from the same package entry.

<!-- snippet: web/src/tests/docs/usage/components.tsx#inline-text -->

```tsx
const paymentNote = (
    <Text className="w-[180pt] text-sm">
        Your payment is due in{' '}
        <Text
            role="strong"
            className="bg-yellow-100"
            style={{ fontWeight: 700 }}
        >
            14 days
        </Text>
        . Include the reference{' '}
        <Text role="code" style={{ color: '#334155', fontSize: 10 }}>
            INV-2026-001
        </Text>
        {' with your transfer. For details, read the '}
        <Link
            src="https://example.com/payment-terms"
            className="text-blue-700 underline"
        >
            payment terms for international bank transfers
        </Link>
        .
    </Text>
)
```

See [links and bookmarks](#images-svg-links-and-bookmarks) for destinations.

#### Labels in a text

Padding, borders, rounded corners, margins, shadows and rings make a label, a badge or a key of a run. It stays a part of the sentence and wraps with it.

<!-- snippet: web/src/tests/docs/usage/components.tsx#inline-boxes -->

```tsx
const orderState = (
    <Text>
        Order 1042 is{' '}
        <Text className="rounded-full bg-green-100 px-1.5 text-xs text-green-800">
            Paid
        </Text>
        . Press{' '}
        <Text
            role="code"
            className="rounded border border-b-2 border-slate-400 px-1"
        >
            Ctrl
        </Text>{' '}
        + P to print it.
    </Text>
)
```

- As in CSS, padding, borders and margins at the left and at the right move the text around the label. Those at the top and at the bottom take up no space: a high label reaches over the lines next to it, so give the paragraph a larger line height, such as `leading-loose`.
- A label that goes on on the next line is open at the break: its corners, side borders and padding are only at its start and its end. `whitespace-nowrap` keeps a short label in one piece.
- The box is as high as the font of the label, not as the line. A run with nothing but a background color still fills the height of its line.
- A space at the start or the end of the label is outside of its box. Use padding for the space inside.
- A label without text is not drawn, unlike in browsers, which show its padding and borders.
- The whole box of a `Link` can be clicked, and those of the labels in it.
- A run has no size, place or layout of its own, and its paragraph decides how lines break. `w-*`, `inline-flex`, `text-center`, `my-2`, `hyphens-auto`, `rotate-*` and other classes without an effect on it give a `NO_EFFECT` warning. Outlines, padding and margins in percent and `box-decoration-clone` are not supported.
- A label that is read against the direction of its paragraph, such as an English one in Hebrew text, has its start and its end where it is read, also when it wraps. In browsers, they follow the paragraph.

### Page flow

<!-- snippet: web/src/tests/docs/usage/components.tsx#flow -->

```tsx
const flow = (
    <>
        <Keep withNext>
            <Text role="h2" className="text-lg font-bold">
                Terms
            </Text>
        </Keep>
        <Text className="widows-3 orphans-3">Long paragraph …</Text>
        <Keep className="mt-4">
            <Text>This block moves to the next page as a whole …</Text>
            <Text>… if it does not fit on this one.</Text>
        </Keep>
        <PageBreak />
        <Text>Appendix A starts on a new page.</Text>
        <Text className="break-before-page">So does appendix B.</Text>
    </>
)
```

| Want                                 | Use                                                                                |
| ------------------------------------ | ---------------------------------------------------------------------------------- |
| Start the next content on a new page | `<PageBreak />`, `break-before-page`, `break-after-page`                           |
| Start it on a left or right page     | `break-before-left`, `break-before-right`, `break-after-left`, `break-after-right` |
| Keep a block on one page             | `<Keep>`, `break-inside-avoid`                                                     |
| Keep a heading with what follows     | `<Keep withNext>`, `keep-with-next` (= `break-after-avoid`)                        |
| Control lines at page breaks         | `widows-*`, `orphans-*` (default 2)                                                |

A kept block that is taller than a page is split anyway; `renderDetailed()` reports it ([diagnostics](#wrap-diagnostics)).

For double-sided printing, right pages are those with an odd number in the document and left pages those with an even one, whatever `numbering` prints on them. When the content would go on with a page of the other side, `break-before-right` and its relatives add a blank page first:

- The blank page counts for `<PageNumber />`, `<TotalPages />` and `odd`/`even`. It belongs to the `<Page>` that ends there and shows its header, footer, background and letterhead, with the `odd` or `even` variant but never `first` or `last`.
- Breaks that meet add one blank page at most: a side wins over a plain page break, and of two sides the later one.
- There is no blank page before the first page of the document and none after its last content.
- On a `<Page>`, or on its first content, `break-before-right` applies to the page it starts with: `<Page className="break-before-right">` for chapters with their own template.

### Columns

`columns-*` lays out the content of a box in columns, for example for terms and conditions or a newsletter. The classes are those of Tailwind CSS v4: a number (`columns-2`), a width (`columns-xs`, `columns-[60mm]`), which gives as many columns as fit, or both (`columns-[3_50mm]`, at most three). `gap-*` or `gap-x-*` sets the space between them, by default 1em. They work on `View`, `Text`, `Cell`, `Page`, and in headers and footers.

<!-- snippet: web/src/tests/docs/usage/components.tsx#columns -->

```tsx
const terms = (
    <View className="columns-2 gap-[6mm] text-justify text-[8pt] hyphens-auto">
        <Text role="h2" className="font-bold keep-with-next">
            1. Scope
        </Text>
        <Text className="mb-2">These terms apply to every order …</Text>
        <Text role="h2" className="font-bold keep-with-next">
            2. Prices
        </Text>
        <Text>Prices are net prices in euros …</Text>
    </View>
)
```

- Content fills the columns of a page from the first to the last and goes on in the first column of the next page. Where it ends, the columns are balanced: they are about equally tall, and what follows the box starts below them.
- `break-before-column` and `break-after-column` start the next column. All rules for [page flow](#page-flow) apply to columns as they do to pages: `<Keep>` and `break-inside-avoid`, `keep-with-next`, `widows-*` and `orphans-*`. Page breaks work in columns too.
- Boxes, tables, links and long paragraphs go on in the next column, with their backgrounds, borders and repeated table headers. As on pages, flex rows, grid rows, images and boxes with a fixed height stay in one piece.
- Tags, text selection and copied text follow the columns. In a right-to-left box, the first column is on the right.
- Columns inside of columns are not supported: they give an `UNSUPPORTED_CLASS` warning, an error in [strict mode](#strict-mode), and the content stays in the column around it. As in CSS, `columns-*` has no effect on flex and grid containers, and none on `Table` and `Row`.
- Two differences from browsers: balanced columns keep `widows-*` and `orphans-*`, even if that makes them taller. If the content does not fit into a box with a fixed height, the columns reach over its bottom edge instead of going on beside it.
- Lines between columns (`column-rule`) and boxes across all columns (`column-span`) are not supported.

### Lists

`List` puts a bullet in front of each `ListItem`, or a number if it is `ordered`:

<!-- snippet: web/src/tests/docs/usage/components.tsx#lists -->

```tsx
const instructions = (
    <List ordered className="gap-1">
        <ListItem>Remove the cover.</ListItem>
        <ListItem>
            Clean <Text className="font-bold">all</Text> of these parts:
            <List className="marker:text-sky-700">
                <ListItem>the filter</ListItem>
                <ListItem>the valve</ListItem>
            </List>
        </ListItem>
        <ListItem>Close the cover.</ListItem>
    </List>
)
```

An item takes text, other components, or both. Next to text of its own, `Text` and `Link` are part of that text, as in a paragraph. Without it, each `Text` is a paragraph.

`className` changes the markers with the classes of Tailwind CSS v4, for example `<List ordered className="list-[lower-alpha]">`:

| Class                                         | Marker                                                                                                                                                  |
| --------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `list-disc`, `list-[circle]`, `list-[square]` | A symbol that is drawn, so every font works                                                                                                             |
| `list-decimal`, `list-[…]`                    | The number of the item, with `decimal-leading-zero`, `lower-alpha`, `upper-alpha`, `lower-roman` or `upper-roman` too, as in `list-[lower-alpha]`       |
| `list-['–_']`                                 | The text between the quotes, with `_` for a space                                                                                                       |
| `list-outside`, `list-inside`                 | In front of the item (the default), or at the start of its first line                                                                                   |
| `marker:*`                                    | Color, font, size, weight and line height of the markers, for example `marker:text-sky-700 marker:font-bold`; without it they look like the item's text |

- The list has a padding of `2em` at its start for the markers, and more for numbers with three digits and up. `ps-8` or another padding replaces it.
- `gap-2` or `space-y-1` leave space between the items.
- `start` is the number of the first item, for example to go on after another list: `<List ordered start={4}>`. An item without a marker (`list-none`) still counts.
- A list in an item has its own bullets or numbers, whatever the list around it has. If the item starts with that list, both markers are on the same line.
- An item can hold several boxes: the marker is on the first line of text, and an item without text has a line for it. An item that goes on on the next page shows its marker once.
- As in CSS, an item with `flex` or `grid` has no marker and is not counted. Put the flex box into the item instead, or write a marker of your own with `<Text role="label">`.
- As functions, they are `list({ ordered: true }, [listItem({}, 'Remove the cover.')])`.
- `<View role="list">` with `<Text role="listitem">` or `<View role="listitem">` in it is the same list without the defaults: it has markers only with a class such as `list-disc`, and needs a padding for them, such as `pl-6`. As in browsers, a `Text` with `truncate` or `overflow-hidden` cuts its own marker off there. In a `ListItem`, put the class on a `Text`.
- [Tagged PDFs](#accessibility) get a list with labels and the way it is numbered, without anything else to set.
- One difference from browsers: with `list-inside`, the marker of an item with boxes starts the first line of its text. Browsers give it a line of its own, which items without text have here too.

## Styling

### className

`className` follows Tailwind CSS v4: the same names, units like the browser (`px` = 0.75 pt, `rem` = 12 pt), print units everywhere (`w-[42mm]`, `text-[10pt]`), arbitrary values, `/opacity` modifiers, important (`p-4!`) and "last class wins" per property, like `tailwind-merge`. No Tailwind build step runs; the engine parses the classes. `clsx`, `cn()` and `twMerge()` return strings, so they work unchanged:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#classname -->

```tsx
import { clsx } from 'clsx'
import { Document, Page, Text, View } from '@rentnerkev/pdf'

function Badge({ overdue }: { overdue: boolean }) {
    return (
        <Text
            className={clsx(
                'rounded px-2 py-0.5 text-xs font-semibold',
                overdue
                    ? 'bg-red-100 text-red-700'
                    : 'bg-teal-50 text-teal-700',
            )}
        >
            {overdue ? 'Overdue' : 'Open'}
        </Text>
    )
}
```

The [support matrix](tailwind-support.md) lists every utility with what it does on paper: rendered, parsed with rendering planned (for example `whitespace-break-spaces`), unsupported with advice, or without effect. Its notes explain partly supported classes such as `inline-block`, `align-*` and `break-before-column`.

Variants with a meaning on paper are active: `first:`, `last:`, `only:`, `odd:`, `even:`, `ltr:`, `rtl:` and `print:` (always). Interactive, dark-mode and responsive variants (`hover:`, `dark:`, `md:`, …) never match and produce an `IGNORED_VARIANT` warning, so components shared with the web app still render.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#variants -->

```tsx
const rows = ['Consulting', 'Travel', 'Hosting'].map((name) => (
    <Text key={name} className="px-2 py-1 odd:bg-gray-50 last:border-b">
        {name}
    </Text>
))
```

### style

Typed camelCase properties win over `className`, like inline styles. Numbers are points; strings are CSS values (`'5mm'`, `'1rem'`, `'calc(100% - 20mm)'`, `var(--token)`, `oklch(…)`).

<!-- snippet: web/src/tests/docs/usage/styling.tsx#style -->

```tsx
const box = (
    <View
        className="border border-gray-300 p-4"
        style={{
            paddingTop: 24,
            width: '80mm',
            backgroundColor: 'oklch(97% 0.01 180)',
        }}
    >
        <Text style={{ fontSize: 9, lineHeight: 1.4 }}>
            Numbers are points.
        </Text>
    </View>
)
```

### Space and lines between children

`space-x-*` and `space-y-*` put space between the children of a box, `divide-x` and `divide-y` lines. The classes are those of Tailwind CSS v4: steps of the theme, negative and arbitrary values (`-space-x-2`, `space-y-[3mm]`), widths, colors and styles of the lines (`divide-y-2`, `divide-gray-300`, `divide-dashed`), and `space-x-reverse` or `divide-y-reverse`, which move the space or the line to the other side of each child.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#space-divide -->

```tsx
const services = (
    <View className="divide-y divide-gray-300">
        {['Setup', 'Maintenance', 'Backup'].map((name) => (
            <View key={name} className="space-y-1 py-2">
                <Text className="font-bold">{name}</Text>
                <Text>Price per month, plus VAT</Text>
            </View>
        ))}
    </View>
)
```

- They set the margin and the border of every child but the last, and a class or `style` of the child itself wins: `mb-0` on one child removes the space below it. Children are the elements that end up in the box: those that a component, a fragment or a list renders count one by one, also if they are `hidden`.
- They work on `Page` and `View` with any layout (block, `flex`, `grid`, `columns-*`) and in table cells. Space and lines go on on the next page. `space-x-*` and `divide-x` follow the text direction.
- On a `Table`, `divide-y` draws lines between its rows, on a `Row` (also with `rowClassName`, `headerClassName` and the `className` of `totals`) `divide-x` draws them between its cells. Header, body and footer rows count together, so one class on the table is enough; in HTML, each section needs its own.
- Rows and cells have no margins. `space-*` on a `Table` or `Row` has no effect and gives a `NO_EFFECT` warning; use `gap-*` on the table instead.
- On an element without children (an image, an SVG or a text), they have no effect either. Between inline texts of a `Text`, they are not supported and give an `UNSUPPORTED_CLASS` warning, an error in [strict mode](#strict-mode); put separate texts into a `View` with `flex`.

### Lines under, over and through text

`underline`, `overline` and `line-through` draw lines, `decoration-*` sets their color, style and thickness, and `underline-offset-*` the distance of an underline from the text. The classes are those of Tailwind CSS v4: `decoration-double`, `decoration-dotted`, `decoration-dashed` and `decoration-wavy`, whole pixels (`decoration-2`), and negative and arbitrary values (`-underline-offset-1`, `decoration-[0.5mm]`, `underline-offset-[20%]`). They work on every element with text and on inline text.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#decorations -->

```tsx
const corrected = (
    <Text>
        The <Text className="line-through decoration-2">old</Text> price is{' '}
        <Text className="underline decoration-double underline-offset-2">
            240.00 EUR
        </Text>
        .
    </Text>
)
```

- Without a class for them, thickness and distance come from the font. `decoration-auto` and `decoration-from-font` both stand for that. Percentages take the font size of the element.
- As in CSS, a line belongs to the element that sets it: it goes on through everything in it in the same color and style, and `no-underline` inside of it does not remove it. With a class for its style, thickness or distance, an underline is also equally thick and straight below words of other sizes and in other fonts; a plain `underline` follows the font of each word. `underline-offset-*` is inherited.
- Lines are at least 0.25 pt thick, so that `decoration-0` is still a line; use `no-underline` for none. They are not interrupted at letters like g and y.

### Aligning items

`justify-*`, `items-*`, `content-*` and `self-*` align what is in `flex` and `grid` boxes. In a `grid`, `justify-items-*` and `justify-self-*` also align items along the row, and `place-items-*`, `place-self-*` and `place-content-*` set both directions with one class.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#alignment -->

```tsx
const signatures = (
    <View className="grid h-[30mm] grid-cols-2 place-items-center">
        <Text>Customer</Text>
        <Text className="justify-self-end">Contractor</Text>
    </View>
)
```

- An item that is not stretched is as wide as its content, or as its `w-*` class says.
- Content that is larger than its box reaches over both edges when it is centered, and over the first one when it is aligned to the end. The `-safe` classes (`justify-center-safe`, `items-end-safe`, `self-center-safe`, `place-content-center-safe`) keep the start of it inside of the box.
- In a `grid`, these classes do not move an `absolute` child; use `top-*`, `left-*` and the like.

`items-baseline` lets the texts of a `flex` or `grid` row stand on one line, whatever their size, line height or font. `self-baseline` does so for single items.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#baseline -->

```tsx
const price = (
    <View className="flex items-baseline gap-[1mm]">
        <Text>from</Text>
        <Text className="text-3xl font-bold">480</Text>
        <Text className="text-xs">EUR per month</Text>
    </View>
)
```

- A `<View>` stands on the line with its first line of text, also if that is in a box inside of it. Padding and borders above the text count. Images and boxes without text stand on the line with their bottom edge.
- The row gets as tall as it needs for this. Each row of `flex-wrap` and each row of a grid has a line of its own.
- Alignment to the last baseline (`items-baseline-last`) is not supported.

### Invisible boxes

`invisible` keeps the space of a box and draws nothing of it: no background, border, shadow or image, and no text. `visible` on an element inside of it shows that element again. Both work on every element, also on inline text, table rows and cells.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#invisible -->

```tsx
function Exercise({ solved }: { solved: boolean }) {
    return (
        <Text>
            Seven times eight is{' '}
            <Text className={solved ? undefined : 'invisible'}>56</Text>.
        </Text>
    )
}
```

- What is invisible is not in the PDF: nobody can select, search or copy its text, it has no tags, and it is left out of bookmarks and of the description of links. An invisible image is not embedded. An invisible link cannot be clicked; in inline text, words in it that are `visible` can.
- A page looks the same with an `invisible` box as with an empty one of the same size, so the size of a gap can still tell something about the text. `hidden` removes the space too.
- An `id` on an invisible box stays a target for links, and an invisible row still counts in [running totals](#tables).
- On a `Page`, `invisible` hides the background, the letterhead and everything on it that is not `visible`. Only the fields in `Document.formFields` stay, because they belong to no box.
- `collapse` is not supported.

### Opacity

`opacity-*` (`opacity-50`, `opacity-[0.35]`) or `style={{ opacity: 0.5 }}` fades a box with everything in it as one picture, as in CSS: parts that overlap do not show through each other, and nested opacities multiply. It works on `Page`, `View`, `Text`, inline text, `Image`, `Svg`, and on tables, rows and cells. A box that continues on the next page keeps its opacity there.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#opacity -->

```tsx
const archived = (
    <View className="border border-gray-300 bg-white p-4 opacity-50">
        <Text>The box, its border and its text fade together.</Text>
    </View>
)
```

- To fade one color only, use its alpha: `bg-black/10`, `text-gray-900/80`.
- `opacity-0` hides content but keeps it in the document: it takes up space, its text can be selected, searched and copied, and screen readers read it. Use [`invisible`](#invisible-boxes) or leave content out of the document if nobody may read it.
- Opacity on a `Page` includes its background, letterhead, header and footer. Form fields never fade; PDF viewers draw them above the page.
- An `absolute` box whose positioned ancestor lies outside of the faded box fades with the same opacity, but as a picture of its own.
- PDF/A-1 forbids transparency, so opacity below 100 % fails there with `STANDARD_VIOLATION`. PDF/A-2 and later allow it.

### Gradients

`bg-linear-*`, `bg-radial-*` and `bg-conic-*` paint a gradient behind a box, with the colors of `from-*`, `via-*` and `to-*`. The classes are those of Tailwind CSS v4: directions and angles (`bg-linear-to-r`, `bg-linear-45`), shapes and centers (`bg-radial-[circle_at_top_left]`), start angles (`bg-conic-180`), stop positions (`from-10%`) and colors with alpha (`to-sky-500/50`). The older names `bg-gradient-to-*` work too. Gradients work on `Page`, `View`, `Text`, inline text, and on rows and cells.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#gradients -->

```tsx
const banner = (
    <View className="rounded-lg bg-linear-to-r from-teal-700 to-sky-500 p-4">
        <Text className="font-bold text-white">Annual report</Text>
    </View>
)
```

- Brackets take a whole gradient with up to 48 stops: `bg-linear-[90deg,#0f766e,#fff_60%,#0ea5e9]`.
- Colors mix in OKLab, like in Tailwind. `/srgb`, `/hsl`, `/oklch` and `/longer` after the class choose another way (`bg-linear-to-r/oklch`). PDFs only mix sRGB colors, so RentnerPDF adds stops in between until every color channel is within 1/255 of the exact color.
- A gradient follows rounded corners and fills the box inside of its borders, as in CSS. Below a translucent border its outer colors go on, where CSS starts the gradient again. The background color (`bg-white`) shows through its transparent colors.
- A box that continues on the next page has one gradient over its whole height, and every page shows its part of it. Inline text on several lines has one gradient along all of them. A gradient on `Page` covers every sheet of its own.
- PDF/A allows all three kinds. Transparent colors fail in PDF/A-1 with `STANDARD_VIOLATION`, like all transparency there.
- Repeating gradients, color hints and gradient text (`bg-clip-text`) are not supported.

### Images behind boxes

`background` puts an image behind a box. It takes the same sources as `Image` and `Svg`: `file('cover.jpg')`, the bytes of a PNG, JPEG, GIF, WebP or `.svg` file, SVG markup, or a `data:` URL. It works on `Page`, `Header`, `Footer`, `View`, `Link` outside of a text, `Keep`, `Row` and `Cell`, and classes of Tailwind CSS place the image.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#backgrounds -->

```tsx
import { file } from '@rentnerkev/pdf'

const dots = `<svg xmlns="http://www.w3.org/2000/svg" width="12" height="12">
    <circle cx="6" cy="6" r="1" fill="#cbd5e1" />
</svg>`

const cover = (
    <View background={dots} className="p-6">
        <View
            background={file('cover.jpg')}
            className="flex h-48 justify-end rounded-lg bg-cover bg-center p-4"
        >
            <Text className="text-xl font-bold text-white">Our year</Text>
        </View>
    </View>
)
```

- As in CSS, an image has its natural size and is repeated in both directions. `bg-no-repeat`, `bg-repeat-x` and `bg-repeat-y` limit that, `bg-repeat-space` puts gaps between whole images, and `bg-repeat-round` scales them until they fit.
- `bg-cover`, `bg-contain` and `bg-size-[…]` set the size: `bg-size-[20mm]`, `bg-size-[50%_auto]`. `bg-center`, `bg-top-right` and the other sides place it, and so does `bg-position-[…]`: `bg-position-[25%_75%]`, `bg-position-[right_5mm_top_5mm]`.
- With an SVG, the background is a pattern of dots, lines or marks that is sharp at every size. As in browsers, one with a `viewBox` keeps its ratio, and one without `width` and `height` is as large as fits into the box, like many icons.
- The image lies above the background color and gradient and below the border and the content. It follows rounded corners, opacity and transforms. The size and the place refer to the box inside of its borders, as in CSS.
- On a `Page`, the image covers every sheet on its own. A box that continues on the next page has one background over its whole height, and every page shows its part of it. On a `Row`, the image goes on behind all cells.
- Repeating an image costs nothing: the PDF contains it once and repeats it with a pattern.
- It is decoration: tagged PDFs mark it as an artifact, and text in a repeated SVG cannot be selected. Use `Image` or `Svg` for content.
- Classes cannot load a file, so `bg-[url(…)]` has no effect. `bg-clip-*`, `bg-origin-*` and `bg-fixed` are not supported.

### Shadows and rings

`shadow-*` and `ring-*` draw around a box, `inset-shadow-*` and `inset-ring-*` inside of it, along its rounded corners. The classes are those of Tailwind CSS v4: sizes (`shadow-sm`, `inset-shadow-xs`, `ring-2`), colors with alpha (`shadow-sky-500/50`), the opacity of a size (`shadow-lg/20`), offsets of rings (`ring-offset-2`) and arbitrary shadows (`shadow-[0_2px_8px_rgb(0_0_0/0.2)]`). They work on `View`, `Text`, `Link`, `Image`, `Svg`, and on tables, rows and cells, and all four add up on one box.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#shadows -->

```tsx
const card = (
    <View className="rounded-lg bg-white p-4 shadow-md ring-1 ring-black/10">
        <Text>Open amount: 1,240.00 EUR</Text>
    </View>
)
```

- As in CSS, shadows and rings take up no space: they do not move other boxes or change page breaks, and they reach over what comes before the box. A shadow around a box is not visible inside of it, even if the box has no background.
- The edge of the page cuts a shadow off, and so does a box with `overflow-hidden` around it.
- A box that continues on the next page shows the shadow and the ring of its part on every page, without an edge at the break.
- Soft shadows stay smooth at every zoom level: the PDF describes their blur with a mesh instead of an image. Boxes of the same size share that mesh, also with other colors, so a list of equal cards needs it only once. Rings and shadows without a blur are plain shapes.
- An arbitrary value has at most 16 shadows. Shadows do not inherit a color; `shadow-inherit` and `ring-inherit` are not supported.
- PDF/A-1 forbids transparency, so soft and translucent shadows fail there with `STANDARD_VIOLATION`. Rings and sharp shadows in opaque colors work. PDF/A-2 and later allow all of them.
- Shadows on `Page` have no effect. On [inline text](#labels-in-a-text), they follow the box of the label. `text-shadow-*`, `drop-shadow-*` and other filters are not supported.

### Transforms

`rotate-*`, `scale-*`, `translate-*` and `skew-*` turn, resize, move and slant a box with everything in it, around its center or the point of `origin-*`. The classes are those of Tailwind CSS v4 with their negative and arbitrary values: `-rotate-45`, `rotate-[12.5deg]`, `-scale-x-100`, `translate-x-1/2`, `origin-top-left`, `origin-[20%_4mm]`. They work on `View`, `Text`, `Link`, `Image`, `Svg`, and on tables, rows and cells. Transforms of nested boxes add up.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#transforms -->

```tsx
const stamped = (
    <View className="relative border border-gray-300 p-4">
        <Text>Quote 2026-014</Text>
        <Text className="absolute top-3 right-4 -rotate-12 text-xl font-bold text-red-700">
            Draft
        </Text>
    </View>
)
```

- As in CSS, the layout uses the box as it is without its transform: the boxes around it do not move, lines and pages break as before, and a turned box may reach over its neighbors and the edge of the page.
- A box that continues on the next page is transformed on every page around the origin of its part there. `break-inside-avoid` keeps it on one page.
- Links, anchors, bookmarks and the elements of the [live preview](#live-preview) follow the box. The clickable area of a link in a PDF is the upright rectangle around the turned box. Text stays selectable and searchable, and tags keep the order of your elements.
- An `absolute` box inside of a transformed one is placed in that box, as if it was `relative`.
- For a stamp on every page, use a [watermark](#watermarks).
- `scale-0` hides a box and its links, but its text stays in the document, as with `opacity-0`.
- Unlike in browsers, a transform does not bring a box to the front: boxes are painted in the order of your elements.
- A [form field](#form-fields) moves with its box, but its text does not turn. Transforms on `Page` and on inline text have no effect. 3D transforms and functions in `transform-[…]` are not supported.

### Themes

The engine starts from Tailwind's default theme plus RentnerPDF's paper tokens (`bg-paper`, `text-ink`, `p-page`). Add the app's tokens from CSS, JS overrides, or both:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#theme -->

```tsx
import { createEngine, themeFromCss } from '@rentnerkev/pdf'

const engine = await createEngine({
    theme: [
        themeFromCss(`
            @theme { --color-brand: #0f766e; --font-display: 'Noto Sans'; }
            .rentner-pdf { --color-brand: #115e59; }
        `),
        { '--spacing-page': '25mm' }, // JS overrides, applied last
    ],
    rootFontSize: 16,
})
const themeWarnings = engine.themeWarnings // INVALID_THEME warnings; [] when sound
```

In Node.js and Bun, read the app's Tailwind entry CSS directly:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#theme-file -->

```tsx
import { themeFromCssFile } from '@rentnerkev/pdf/node'

const appEngine = await createEngine({
    // Follows relative and @rentnerkev/* imports; tailwindcss is built in.
    theme: await themeFromCssFile('src/styles.css'),
})
```

- The reader takes `@theme` blocks, custom properties on `:root` and on `.rentner-pdf` (`scopes` option), and `@media print`; it never runs Tailwind. Keep dark web values on `:root` and paper values in `.rentner-pdf`; the shared `--rentner-*` tokens default to paper colors.
- Override order: Tailwind default → `@rentnerkev/pdf/tailwind.css` → app CSS (`@theme`, `:root`, scopes) → JS overrides.
- `themeFromCss(css)` works in any runtime; `themeFromCssFile()` (`@rentnerkev/pdf/node`) follows relative imports and `@rentnerkev/*` packages. `rootFontSize` changes what `1rem` is.
- Broken CSS never throws: problems are `INVALID_THEME` warnings in `engine.themeWarnings`. With `configurePdf()`, they go to `onWarning`, or to the console during development.

### Editor support

Install [Tailwind CSS IntelliSense](https://marketplace.visualstudio.com/items?itemName=bradlc.vscode-tailwindcss) and:

- in a React/Tailwind project, add one line after `@import 'tailwindcss';` in the CSS entry: `@import '@rentnerkev/pdf/tailwind.css';`
- in a Bun or Node.js service without a frontend, run `bun add -d tailwindcss` and create an editor-only `pdf.css` with both imports and your `@theme` tokens (`themeFromCssFile('pdf.css')` reuses it);
- for `cn()`, `clsx()` and the table props, add to `.vscode/settings.json`:

```json
{
    "tailwindCSS.classFunctions": ["cn", "clsx", "twMerge"],
    "tailwindCSS.classAttributes": [
        "class",
        "className",
        "rowClassName",
        "headerClassName",
        "cellClassName"
    ],
    "tailwindCSS.experimental.classRegex": ["[cC]lassName:\\s*['\"]([^'\"]*)"]
}
```

The `classRegex` line covers `className` keys in data-table `columns`, `totals` and `runningTotals`, as well as in factory props. Completions and hovers then include the print utilities (`keep-with-next`, `widows-2`, `repeat-header`) and the tokens `bg-paper`, `text-ink` and `p-page`. The language server needs a few seconds after the editor starts before the first suggestions appear.

`cn()` works unchanged. To let `twMerge` dedupe the print utilities too:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#tailwind-merge -->

```tsx
import { extendTailwindMerge } from 'tailwind-merge'
import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf'

// twMerge that also knows the print utilities: 'widows-2 widows-3' → 'widows-3'
export const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)
```

## Tables

### Element tables

`Table` holds `Row`s, a `Row` holds `Cell`s. Header rows come first and repeat on every page; footer rows come last and repeat too (`repeatHeader`, `repeatFooter`).

<!-- snippet: web/src/tests/docs/usage/tables.tsx#element-table -->

```tsx
import { Cell, numberFormat, Row, Table } from '@rentnerkev/pdf'

const euro = numberFormat('de-DE', 'EUR')

const items = (
    <Table
        columns={[
            { width: '1fr' },
            { width: '20mm', align: 'right' },
            { width: '30mm', align: 'right', sum: true, format: euro },
        ]}
        runningTotals="Subtotal"
        cellClassName="px-2 py-1"
        className="text-sm"
    >
        <Row header className="border-b font-bold">
            <Cell>Item</Cell>
            <Cell>Qty</Cell>
            <Cell>Amount</Cell>
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell>Consulting</Cell>
            <Cell>8</Cell>
            <Cell value={120_000} />
        </Row>
        <Row className="odd:bg-gray-50">
            <Cell colSpan={2}>Travel expenses (flat rate)</Cell>
            <Cell value={14_550} />
        </Row>
        <Row footer className="border-t font-bold">
            <Cell colSpan={2}>Total</Cell>
            <Cell value={134_550} />
        </Row>
    </Table>
)
```

- `columns[i]`: `width` (points, `'auto'` (default), `'1fr'`, `'30mm'`, `'25%'`, `'min-content'`, `'max-content'`), `align`, and for number columns `sum` and `format`.
- `<Cell value={cents} />` shows an integer in minor units with the column's `format`; keep money in cents, never floats.
- `numberFormat('de-DE', 'EUR')` is the `format` for amounts as a locale writes them, `1.234,56 €` here. It counts in the minor unit of the currency (ISO 4217): cents, but whole yen. For other numbers, write the format yourself: `{ minorUnits, decimal, group, prefix, suffix }`. A format groups the digits 0 to 9 by three, so `numberFormat()` throws a `RangeError` for locales that write amounts in another way, such as `en-IN`. Negative amounts start with the minus sign in every locale.
- `formatAmount(cents, format)` writes the same text as the cells, for an amount outside a table.
- `cellClassName` applies to every cell first. `colSpan` and `rowSpan` span cells; `align-top`/`align-middle`/`align-bottom` place cell content. A table breaks between rows and starts on the next page when its header and first row do not fit.
- Rows stay whole by default. With `splitRows`, a body row taller than the space left on a page splits: its cells' content breaks like a block's and the row continues below the repeated header rows. Rows with `break-inside-avoid` stay whole when they fit on a page; rows joined by `rowSpan` never split.
- `odd:`/`even:` count rows within their section, so `odd:bg-gray-50` stripes the body from its first row.
- `runningTotals="Subtotal"` adds carried-forward and brought-forward rows with the sums of the `sum` columns where the table breaks. An object takes `label` for both rows or `carryForwardLabel` and `broughtForwardLabel` for one each, and `className`. Without `runningTotals` or, in a data table, `totals`, no row shows a `sum`: a `NO_EFFECT` warning says so.

### Data tables

For long tables, pass rows as data: they travel to the engine as compact columns instead of thousands of elements (a 10,000-row table renders in about 0.6 s natively).

<!-- snippet: web/src/tests/docs/usage/tables.tsx#data-table -->

```tsx
import type { TableColumn } from '@rentnerkev/pdf'

interface Booking {
    readonly date: string
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 2_000 }, (_, index) => ({
    date: `2026-${String((index % 12) + 1).padStart(2, '0')}-01`,
    text: `Booking ${index + 1}`,
    cents: ((index * 7_919) % 50_000) - 10_000,
}))

const columns = [
    { key: 'date', header: 'Date', width: '25mm' },
    { key: 'text', header: 'Text', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Booking>[]

const ledger = (
    <Table
        data={bookings}
        columns={columns}
        cellClassName="px-2 py-0.5"
        headerClassName="bg-gray-100 font-bold"
        rowClassName="odd:bg-gray-50"
        totals={{ label: 'Total', className: 'border-t font-bold' }}
        runningTotals={{
            carryForwardLabel: 'Carried forward',
            broughtForwardLabel: 'Brought forward',
            className: 'italic',
        }}
        className="text-xs"
    />
)
```

- `satisfies TableColumn<Row>[]` checks `key` against the row type; `format` and `sum` are only allowed on number properties. Columns with `format` or `sum` hold integer minor units; others show strings and `String(number)`.
- `rowClassName` (body rows), `headerClassName` (header row from the columns' `header`s), a column's `className` (its body cells). `totals="Total"` or `totals={{ label, className }}` adds a row with the grand totals once after the last row (`repeatFooter` repeats it on every page).

`Row` children and custom cells mix into a data table:

<!-- snippet: web/src/tests/docs/usage/tables.tsx#data-table-rows -->

```tsx
import { type PdfNode, Text } from '@rentnerkev/pdf'

const statementColumns = [
    { key: 'date', header: 'Date', width: '25mm' },
    {
        key: 'text',
        header: 'Text',
        width: '1fr',
        cell: (booking) => (
            <Cell>
                <Text className="font-bold">{booking.text}</Text>
                <Text className="text-gray-500">Booked {booking.date}</Text>
            </Cell>
        ),
    },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
        // `null` keeps the plain cell; a cell without children restyles it.
        cell: (booking) =>
            booking.cents < 0 ? <Cell className="text-red-700" /> : null,
    },
] satisfies TableColumn<Booking, PdfNode>[]

const statement = (
    <Table
        data={bookings.slice(0, 100)}
        columns={statementColumns}
        cellClassName="px-2 py-0.5"
        headerClassName="font-bold"
        totals={{ label: 'Total', className: 'border-t font-bold' }}
        splitRows
    >
        <Row header className="bg-gray-100">
            <Cell colSpan={3}>Account 4711</Cell>
        </Row>
        <Row before={50} className="italic">
            <Cell colSpan={3}>Second half</Cell>
        </Row>
        <Row footer>
            <Cell colSpan={3}>All amounts in euros.</Cell>
        </Row>
    </Table>
)
```

- `header` rows go above the header row built from the columns, `footer` rows below the totals row, and body rows before the item of `data` at index `before` (after the last item without it). `odd:`/`even:` count body rows together with the data rows; their `value` cells add to the sums.
- A column's `cell(row, index)` returns a `Cell` for every item of `data`; `null` or `undefined` keeps the plain cell. The cell gets the table's `cellClassName` and the column's `className` first; without children it shows the column's value. `colSpan`, `rowSpan` and `value` are not allowed. With the factories, `cell` returns `cell()` nodes.
- Custom cells travel as elements, not as compact columns: for very long tables, prefer column classes where a cell needs no content of its own.

### One line between cells

Each cell has its own border, so two cells with `border` next to each other have two lines between them. With `border-collapse` on the `Table`, they share one, as in browsers. `border-separate` is the default.

<!-- snippet: web/src/tests/docs/usage/tables.tsx#border-collapse -->

```tsx
const grid = (
    <Table
        columns={[{ width: '1fr' }, { width: '30mm', align: 'right' }]}
        className="border-collapse border-2 border-gray-700"
        cellClassName="border border-gray-400 px-2 py-1"
    >
        <Row header className="border-b-2 border-gray-700 font-bold">
            <Cell>Item</Cell>
            <Cell>Hours</Cell>
        </Row>
        <Row>
            <Cell>Consulting</Cell>
            <Cell>8</Cell>
        </Row>
        <Row>
            <Cell>Support</Cell>
            <Cell>3</Cell>
        </Row>
    </Table>
)
```

- Where borders meet, one of them wins: the wider one, then `border-double` over solid, `border-dashed` and `border-dotted`, then that of a cell over that of a row over that of the table, then that of the first cell or row. `border-hidden` always wins and leaves no line there, whereas `border-none` lets the others win.
- Rows have their own borders either way; with `border-collapse`, they share their lines with the cells. `divide-*` on the table or a row works like borders of its rows or cells.
- The line lies in the middle: each cell keeps room for one half of it, and the table for the outer half. Gaps and the padding of the table and its rows do not apply, and `rounded-*` rounds only backgrounds.
- The lines belong to the table. So `opacity-*`, `invisible` and transforms on a row or a cell do not change them, as in browsers; on the table, they do.
- Where the table goes on on the next page, both pages have the whole line between the last row and the next one; browsers print only one half on each page. Repeated header and footer rows keep the lines of the table around them, and rows with running totals have lines like all others.
- On other components, both classes give an `UNSUPPORTED_CLASS` warning.

## Page templates and placeholders

<!-- snippet: web/src/tests/docs/usage/templates.tsx#templates -->

```tsx
import {
    file,
    Footer,
    Header,
    Marker,
    Page,
    PageNumber,
    Text,
    TotalPages,
} from '@rentnerkev/pdf'

const report = (
    <Page
        size="A4"
        className="px-[20mm] pt-[45mm] pb-[15mm]"
        letterhead={file('letterhead.pdf')}
        last={{ letterhead: null }}
    >
        <Header on="first" />
        <Header className="mb-[8mm] border-b pb-1 text-xs text-gray-500">
            <Text>
                <Marker name="chapter" />
            </Text>
        </Header>

        {chapters}

        <Footer className="mt-[6mm] text-right text-xs">
            <Text>
                Page <PageNumber /> of <TotalPages />
            </Text>
        </Footer>
        <Footer on="even" className="mt-[6mm] text-xs">
            <Text>
                Page <PageNumber />
            </Text>
        </Footer>
    </Page>
)
```

- `<Header>` and `<Footer>` repeat on every page the template creates, inside the page padding; the content takes the space between them. They take the props of `<View>`, so `mb-*` on the header and `mt-*` on the footer are the distance to the content.
- They belong directly inside `<Page>`, also in a fragment or as the root of your own component such as `<ReportHeader />`. Their place among the other children does not matter.
- `on="first"`, `"last"`, `"odd"` or `"even"` limits a header or footer to those pages. Without children and `background`, for example `<Header on="first" />`, these pages have none. A page takes its header and its footer from `last`, `first`, `odd`/`even`, then the one without `on`.
- The `Page` props `first`, `odd`, `even` and `last` change the `letterhead` on those pages in the same order; `null` removes it.
- `<PageNumber />`, `<TotalPages />` and `<Marker name />` go inside `Text` (or a `Cell`) and become real text after pagination. `marker="chapter"` on a `Text` sets the running marker (like CSS `string-set`), and so does `marker={{ name, value }}` on a `View`, `Image`, `Svg` or `Table` where the box starts; `<Marker select="first" | "last" | "start" | "first-except" />` shows it.
- `mirrorMargins` mirrors the margins for double-sided printing: on even pages the left and right page padding swap places, so the wider inner (binding) margin is on the right. Headers, footers and content keep their width and move with it.
- `letterhead={file('letterhead.pdf')}` draws the first page of an existing PDF behind the content: company stationery without re-creating it. The bytes of a PDF work as well, and `{ src: file('letterhead.pdf'), page: 1 }` takes its second page. With a `standard`, the native engine draws the page again instead of embedding it, and the WebAssembly engine refuses it ([PDF/A](#pdfa-and-attachments)).

The same as props of `<Page>`: `header`, `footer` and, for some pages, `first={{ header, footer }}` and so on, where `null` removes one. Write each header and footer once, as a component or as a prop. The [factories](#factories) use these options.

<!-- snippet: web/src/tests/docs/usage/templates.tsx#region-props -->

```tsx
const letter = (
    <Page
        size="A4"
        className="p-page"
        header={<Text className="mb-[8mm]">Example Ltd</Text>}
        first={{ header: null }}
    >
        {chapters}
    </Page>
)
```

Every `Page` is a section. `numbering` restarts or restyles the page numbers (also as PDF page labels); `<TotalPages scope="section" />` counts the section's pages:

<!-- snippet: web/src/tests/docs/usage/templates.tsx#numbering -->

```tsx
const preface = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1, format: 'lower-roman' }}
    >
        <Text>Preface</Text>
        <Footer className="text-center text-xs">
            <Text>
                <PageNumber />
            </Text>
        </Footer>
    </Page>
)
const body = (
    <Page size="A4" className="p-page" numbering={{ start: 1 }}>
        {chapters}
        <Footer className="text-center text-xs">
            <Text>
                <PageNumber /> / <TotalPages scope="section" />
            </Text>
        </Footer>
    </Page>
)
```

Formats: `'decimal'`, `'lower-roman'`, `'upper-roman'`, `'lower-alpha'`, `'upper-alpha'`.

### Watermarks

An `absolute` box in the `<Header>` is on every page and takes up no space:

<!-- snippet: web/src/tests/docs/usage/templates.tsx#watermark -->

```tsx
const draft = (
    <Page size="A4" className="p-page">
        <Header>
            <Text className="absolute inset-x-0 top-[100mm] -rotate-45 text-center text-[96pt] font-bold text-gray-200">
                DRAFT
            </Text>
        </Header>
        {chapters}
    </Page>
)
```

- The header is painted before the content, so the text of the page stays readable over it. A box with a background covers it.
- `top-*` and `inset-x-*` count from the header, which starts inside the page padding.
- A `<Header on="first">` replaces the header without `on` there, so give it the watermark too.
- Screen readers skip it, like everything in a header.

### Tables of contents and page references

`<TocEntry>` is a line of a table of contents: a label and the page number of its `target`, the `id` of a node. A click goes there. `<PageReference>` writes the same number into a text, without a link.

<!-- snippet: web/src/tests/docs/usage/templates.tsx#contents -->

```tsx
import { PageReference, TocEntry, View } from '@rentnerkev/pdf'

const parts = [
    { id: 'delivery', title: 'Delivery' },
    { id: 'payment', title: 'Payment' },
]

const terms = (
    <Page size="A4" className="p-page">
        <Text role="h1">Contents</Text>
        <View role="toc">
            {parts.map(({ id, title }) => (
                <TocEntry target={id} label={title} />
            ))}
        </View>
        {parts.map(({ id, title }) => (
            <View className="break-before-page">
                <Text role="h1" id={id}>
                    {title}
                </Text>
                <Text>
                    Invoices are explained on page{' '}
                    <PageReference target="payment" />.
                </Text>
            </View>
        ))}
    </Page>
)
```

- You list the entries yourself, for example from the array that also makes the chapters.
- The numbers are those of the finished pages, in the `numbering` format of the target's page. `format` changes it.
- To make a page reference clickable, put it into a link: `<Link src="#payment">page <PageReference target="payment" /></Link>`.
- `className` styles an entry: `pl-4` for a second level, `font-bold` for a chapter.
- `role="toc"` on the box around the entries tags them as a table of contents for [screen readers](#accessibility).
- A `target` without a node is an `INVALID_DOCUMENT` error.
- With the [factories](#factories), use `tocEntry()` and `pageReference()`.

## Images, SVG, links and bookmarks

<!-- snippet: web/src/tests/docs/usage/assets.tsx#images -->

```tsx
import { file, Image, Svg, View } from '@rentnerkev/pdf'

const logo = file('logo.png') // PNG, JPEG, GIF or WebP
const seal = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 40 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
</svg>`

const header = (
    <View className="flex items-center justify-between">
        <Image src={logo} alt="Muster GmbH" className="w-32" />
        <Svg src={seal} alt="Seal" className="size-10" />
        <Image src={logo} alt="" className="h-20 w-40 object-contain" />
    </View>
)
```

- `Image` takes `file('logo.png')`, the file's bytes (`Uint8Array`, `Buffer` or `ArrayBuffer`) or a base64 `data:` URL: PNG (with alpha), JPEG (embedded unchanged), GIF (first frame) and WebP. A string is never read as a path, and RentnerPDF fetches no other URL.
- Sizing works like an HTML `<img>` with Tailwind's preflight: natural size (one image pixel per CSS pixel), at most the container width, aspect ratio kept. `aspect-*` classes replace the ratio of the image. With both sizes set, or with an `aspect-*` class, `object-contain`, `object-cover` and `object-*` positions fit it. A picture does not widen the flex and grid columns around it, not even with a fixed height. It does with `min-w-fit`, and with `max-w-none` or another maximum that is not a percentage, unless its width is one (`w-full`).
- `Svg` takes markup, `file('logo.svg')`, UTF-8 `.svg` bytes or a `data:` URL, in base64 or percent-encoded. Basic shapes, paths, gradients and clipping draw as vectors. `transform` works as an attribute and as CSS (`style="transform: rotate(45deg)"`, `<style>` rules), which replaces the attribute as in browsers; `transform-origin` defaults to `0 0` of the view box. Text uses the engine's fonts and stays selectable. Embedded PNG, JPEG, GIF and WebP images use `data:` URLs. Links (`<a>`) draw their content without a PDF link. A `<switch>` draws its first child that draws and whose `requiredExtensions` and `systemLanguage` pass; no extension is supported, so Illustrator's editing data is skipped without a warning. Filters, masks, patterns, animation, `foreignObject`, external references and the CSS `font` shorthand produce `UNSUPPORTED_SVG_FEATURE` warnings. Strict mode turns these into `UNSUPPORTED_IMAGE` errors.
- The same file, buffer or `data:` URL used twice is embedded once, and the engine cache decodes the same logo once across renders.

### Files of your project

`file()` marks the path of a file, and the render reads it. It works for `src` of `Image` and `Svg`, for `background`, for `letterhead` and for `src` of an attachment:

<!-- snippet: web/src/tests/docs/usage/files.tsx#files -->

```tsx
import { file, Image, Page } from '@rentnerkev/pdf'

const letter = (
    <Page className="p-page" letterhead={file('letterhead.pdf')}>
        <Image src={file('logo.png')} alt="Muster GmbH" className="w-32" />
    </Page>
)
```

- The path starts at the working directory, like the paths of `fonts`. `file(new URL('./logo.png', import.meta.url))` starts at the module instead.
- Every render reads a file once, however often the document has it. A changed file shows in the next render.
- A missing file fails with `INVALID_DOCUMENT`, its full path and the place in the document.
- **Never pass a value from a user to `file()`**: it could show any file of your server. Everything else is safe: a string or JSON from a user is never read as a path.
- The file is read while other work of the process waits. That is no matter for a logo; read large files and files on a network drive yourself, with `readFile()`, and pass the bytes.
- Browsers and Cloudflare Workers have no files of the project. `file()` fails there and says what to pass instead: import the file, as below, or fetch it.

A bundler can put pictures and fonts into the code. The app then needs no files next to the build. With Vite, `?inline` gives any file as a `data:` URL, and `?raw` gives an SVG as markup:

<!-- snippet: web/src/tests/docs/usage/inline-assets.tsx#inline -->

```tsx
import { createEngine, Image } from '@rentnerkev/pdf'
import brandFont from './Brand-Regular.ttf?inline'
import photo from './photo.jpg?inline'

const engine = await createEngine({ fonts: [brandFont] })
const cover = <Image src={photo} alt="Green hills" />
```

A file is a third larger in the code than on disk, so import large ones in server code only, and prefer WOFF2 for fonts.

<!-- snippet: web/src/tests/docs/usage/assets.tsx#links -->

```tsx
import { Anchor, Link, Text } from '@rentnerkev/pdf'

const navigation = (
    <>
        <Text role="h1">Contract</Text>
        <Link href="#terms">
            <Text className="text-blue-700 underline">See the terms</Text>
        </Link>
        <Link href="https://example.com">
            <Text>example.com</Text>
        </Link>
        <Link href="mailto:info@example.com">
            <Text>info@example.com</Text>
        </Link>
        <Text role="h2" id="terms" className="break-before-page">
            Terms
        </Text>
        <Anchor id="appendix" bookmark="Appendix" />
        <Text role="h2" bookmark={false}>
            Not in the outline
        </Text>
    </>
)
```

- `Link` wraps boxes or flows inline inside `Text`. Use `href` or `src` for the destination. If both are supplied, `href` wins. A `#id` destination jumps to a node with that `id` or to an `Anchor`. IDs also work from other documents (`contract.pdf#terms`). The viewer opens `https:`, `http:`, `mailto:` and `tel:` URIs.
- `Text` with `role="h1"` … `"h6"` becomes a bookmark at its level. `bookmark="Title"` or `{ title, level }` adds or renames one; `false` removes it.

### QR codes

`QrCode` draws a text as a QR code, sharp at every size and without a library or a picture:

<!-- snippet: web/src/tests/docs/usage/qr-codes.tsx#qr -->

```tsx
import { QrCode, Text, View } from '@rentnerkev/pdf'

const guestNetwork = 'WIFI:T:WPA;S:Guests;P:example-password;;'

const codes = (
    <View className="flex items-start gap-4">
        <QrCode
            value="https://example.com/orders/2026-0042"
            className="w-[25mm]"
        />
        <View>
            <QrCode
                value={guestNetwork}
                alt="Access to the guest network"
                errorCorrection="Q"
                className="w-[30mm] text-blue-900"
            />
            <Text className="text-xs">Scan for Wi-Fi</Text>
        </View>
    </View>
)
```

- `value` is any text: a link, a number, a contact as a vCard, or the access to a Wi-Fi network. The code is always the smallest one that holds it, up to 2,331 bytes with the default level and 2,953 bytes with `errorCorrection="L"`. A longer text fails with `INVALID_DOCUMENT`. Umlauts and emoji take two to four bytes each.
- `alt` says in [tagged PDFs](#accessibility) where the code leads, because nobody can hear that from a pattern. Without it, that is the `value`, or just "QR code" for a value that nobody wants to hear: over 200 characters, several lines such as a contact or a payment, or the access to a Wi-Fi network. Set `alt` for these, and wherever you can say more than the link does.
- Print the link or number as text as well, for those who cannot scan it.
- `errorCorrection` is how much of the code may be dirty or covered: about 7% with `L`, 15% with `M` (the default), 25% with `Q` and 30% with `H`. A higher level makes the code larger.
- Without a width, each square of the code measures 0.53 mm. Give it a width with `w-*` or `size-*`, but keep each square at 0.4 mm or more on paper: a link of 60 characters has 33 squares and 8 for the margin, so 17 mm at least. In a `flex flex-col`, the code grows to the width of the column like any picture, unless it has a width or `self-start`.
- The squares have the text color, such as `text-blue-900`, and what is behind the code shows through between them. Keep the code much darker than its background. Many scanners cannot read a light code on a dark background.
- A margin of four squares belongs to the code. `quietZone={false}` leaves it out where the page is empty around it anyway.
- As a function, it is `qrCode({ value })`. The [invoice components](recipes/zugferd.md#qr-code-for-the-transfer) have a code that fills in a transfer.

### Notes

`Note` adds a comment for the reader of the PDF: a small icon that opens a window with the text. It suits drafts, for example questions about a contract:

<!-- snippet: web/src/tests/docs/usage/notes.tsx#notes -->

```tsx
import { Note, Text, View } from '@rentnerkev/pdf'

const offer = (
    <View className="rounded border p-4">
        <Note title="Accounting" color="#fda4af">
            The VAT ID is missing.
        </Note>
        <Text>
            Delivery in week 7
            <Note title="Sales" date="2026-12-30">
                Does the customer know this date?
            </Note>
            , free of charge
        </Text>
    </View>
)
```

- In a `Text`, the icon is next to the text before it, and moves with it to the next line or page. As a child of a `Page`, a box or a `Cell`, it is in the top right corner, several from right to left. Notes of a `Page` are on its first page.
- A note takes no space, so the document has the same lines and pages without it. The icon can cover what is under it. The space in front of a note belongs to the text, so write `word<Note>…</Note>`.
- The text is plain, with `{'\n'}` for a new line. `title` is above it, often with the name of the author, `color` is that of the icon and of the window, and `date` is shown by many readers. A note without a `date` has none.
- The icon is 12 pt wide at every zoom in readers that support it, and also printed. For copies without notes, render the document without them, for example with `{isDraft && <Note>…</Note>}`.
- [`<PdfViewer>`](#pdf-viewer) and [`<PdfPreview>`](#live-preview) show the text of a note when the pointer is over it or it has the focus. In tagged PDFs, notes come after the text or box that they belong to, and all PDF/A versions and PDF/UA-1 allow them.
- A form field cannot have a note; put it next to the field.
- As a function, it is `note('Check the price')` or `note({ title: 'Sales' }, 'Check the price')`, among the parts of a `text()` or the children of a `page()`, `view()` or `cell()`.

## Languages, scripts and typography

### Fonts and fallback

The bundled Noto Sans covers Latin, Greek and Cyrillic. For other scripts and emoji, register fonts that cover them; text falls back per character through the registered fonts.

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#fonts -->

```tsx
import { createEngine, Document, Page, Text, View } from '@rentnerkev/pdf'

// Text falls back per character: the font-family stack, the default family
// (the first registered font's), every registered font in this order, then
// the bundled Noto Sans. Emoji prefer color fonts.
const engine = await createEngine({
    fonts: [
        'fonts/NotoSansHebrew-Regular.ttf',
        'fonts/NotoColorEmoji.ttf', // COLR or CBDT
        'fonts/OpenSans-Variable.ttf', // one file, every weight
    ],
})
```

- **Files:** TrueType, OpenType, WOFF2 and WOFF files work on every backend, static and variable. The PDF looks the same as with the uncompressed font. Families whose characters are split into several files, such as `latin` and `latin-ext` of Google Fonts, need no settings: register the files you need. Files with the same family, weight, width and style complete each other in registration order.
- **Names:** the family is the name in the file, and `font-semibold` picks the file with that weight. Some web fonts name each weight as a family of its own, such as `Poppins SemiBold`. They belong to `Poppins` as well: `font-['Poppins'] font-semibold` and `font-['Poppins_SemiBold']` give the same text. The PostScript name in the file (`Poppins-SemiBold`) and its weight must say the same, so families that are only called like a weight, such as `Archivo Black`, stay apart. A file `Noto Sans SemiBold` adds this weight to the bundled Noto Sans, while a file that is just called `Noto Sans` replaces it.
- **Fallback order:** the `font-family` stack (`font-['Inter',sans-serif]`), the default family (the first registered font's, with all its weights; a condensed or expanded font stays on its own), every other registered font in registration order, then the bundled Noto Sans. Emoji (`😀`, `👍🏽`, `🇩🇪`, `1️⃣`, joined sequences) prefer color fonts and stay one glyph; other characters prefer fonts without color glyphs. Characters no font covers draw as empty boxes and produce a `MISSING_GLYPH` warning; `strict` makes it a `FONT_NOT_FOUND` error.
- **Missing families:** text whose `font-family` names no registered family uses the default family and produces an `UNREGISTERED_FONT` warning, once per family and document. It names the family, the font used instead and the registered families with their weights, with a `suggestion` for a misspelled name. This applies to classes, `style`, theme tokens and SVG text. `font-serif` and `font-mono` need a font of their own too: register one and set `--font-serif` or `--font-mono` to its family. The default `font-sans` stands for the default family and does not warn.
- **Faces:** a family's faces are separate files; `font-bold`, `italic` and `font-stretch-*` pick them by CSS font matching. Register the fonts you need. Set `style.fontSynthesis` to `'weight'`, `'style'` or `'weight style'` to synthesize a missing bold or italic face. The default is `'none'`.
- **Scripts:** Arabic, Hebrew, Devanagari, Thai, Chinese and other scripts are shaped with their script and the text's `lang` (for language-specific forms). Thai, Lao, Khmer and Myanmar break between dictionary words, which the browser loads with the first such text; Chinese and Japanese between characters, never before closing punctuation.

A variable font is registered once and serves every weight, width and slant its axes cover; `font-*`, `font-stretch-*` and `italic` select the instance, and `fontVariationSettings` (or `[font-variation-settings:'wght'_650]`) sets axes directly:

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#variable -->

```tsx
const weights = (
    <View className="font-['Open_Sans']">
        <Text className="font-light">Light</Text>
        <Text className="font-semibold font-stretch-condensed">
            SemiBold Condensed
        </Text>
        <Text style={{ fontVariationSettings: "'wght' 650" }}>Settings</Text>
    </View>
)
```

### Right-to-left

`dir="rtl"` (on `Document`, `View`, `Text`, `Table` or `Cell`) works like HTML's `dir`:

<!-- snippet: web/src/tests/docs/usage/i18n.tsx#direction -->

```tsx
const invoice = (
    <Document lang="he" dir="rtl">
        <Page className="p-page">
            {/* text-start is the right edge, flex rows run right to left */}
            <Text className="text-start text-lg font-bold">חשבונית 2026</Text>
            <View className="flex flex-row justify-between border-b ps-4">
                <Text>סה״כ</Text>
                <Text>₪ 1,234.00</Text>
            </View>
            <Text dir="ltr" lang="en">
                Reference: INV-2026-0042 🎉
            </Text>
        </Page>
    </Document>
)
```

- It sets the paragraph direction (`text-start`/`text-end`, the order of mixed text), runs flex rows, grid and table columns from the right, maps logical sides (`ps-*`, `ms-*`, `border-s`, `start-*`) and activates the `rtl:`/`ltr:` variants. `dir="auto"` takes the direction of the first strong character: per line of a `Text`, from the first text inside for a container.
- Without any `dir`, layout runs left to right and every line of text detects its own direction, so an Arabic paragraph is still right-aligned by `text-start`.
- Copy and paste, search and text extraction read right-to-left text in logical order.

### White space

A `Text` keeps a line feed as a line break and collapses other runs of spaces and tabs into one space, like CSS `white-space: pre-line`. These inherited utilities change that for a paragraph or a nested run:

| Utility                         | Spaces and tabs | Line feeds     | Wrapping          |
| ------------------------------- | --------------- | -------------- | ----------------- |
| `whitespace-pre-line` (default) | Collapse        | Break the line | Wraps             |
| `whitespace-normal`             | Collapse        | Become spaces  | Wraps             |
| `whitespace-nowrap`             | Collapse        | Become spaces  | Stays on one line |
| `whitespace-pre`                | Stay            | Break the line | Stays on one line |
| `whitespace-pre-wrap`           | Stay            | Break the line | Wraps             |
| `text-nowrap`, `text-wrap`      | Unchanged       | Unchanged      | One line or wraps |

- Text that stays on one line also ignores `overflow-wrap`, `break-all` and hyphenation. It overflows its box unless the text or a container hides overflow (`overflow-hidden`) or the text is [truncated](#truncated-text).
- A nested run with `whitespace-nowrap` stays on one line while the paragraph around it wraps. Between two runs, their nearest common ancestor decides whether the line may wrap, as in CSS.
- With `whitespace-normal` or `whitespace-nowrap`, a line feed between two Chinese or Japanese characters disappears instead of becoming a space, as CSS specifies.
- A preserved tab advances to the next multiple of eight characters, counted from the start of the paragraph or the last line feed. Preserved spaces at the end of a wrapped line hang into the margin, as in CSS.
- `whitespace-break-spaces` currently lays out like `whitespace-pre-wrap`.

Typed `style` accepts `whiteSpace` with the CSS values `'normal'`, `'nowrap'`, `'pre'`, `'pre-line'`, `'pre-wrap'` and `'break-spaces'`.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#white-space -->

```tsx
const releaseNote = (
    <View className="flex w-[140pt] flex-col gap-1">
        <Text>{'Muster GmbH\nMusterstraße 1\n12345 Musterstadt'}</Text>
        <Text>
            Run{' '}
            <Text role="code" className="bg-slate-100 whitespace-pre-wrap">
                {'git  push  --tags'}
            </Text>{' '}
            before <Text className="whitespace-nowrap">v1.2.1 ships</Text>.
        </Text>
        <Text className="text-xs whitespace-pre">
            {'release:\n  tag: v1.2.1\n\t- white space modes'}
        </Text>
    </View>
)
```

### Word breaking

Use these inherited utilities to wrap URLs, email addresses and identifiers in narrow boxes.

| Utility                            | Behavior                                                                                                      |
| ---------------------------------- | ------------------------------------------------------------------------------------------------------------- |
| `wrap-break-word` or `break-words` | Allows an emergency break inside a token that would overflow. Keeps the token's normal minimum content width. |
| `wrap-anywhere`                    | Allows the same emergency breaks and counts them when measuring minimum content width in flex and grid.       |
| `break-all`                        | Allows character-level breaks within words, even when the whole word would fit on the next line.              |
| `break-keep`                       | Keeps Chinese, Japanese and Korean text together where it would normally break between characters.            |
| `wrap-normal`                      | Resets `overflow-wrap` to its default.                                                                        |
| `break-normal`                     | Resets both `word-break` and `overflow-wrap` to their defaults.                                               |

These breaks preserve grapheme clusters and add no hyphen. Typed `style` accepts `wordBreak: 'normal' | 'break-all' | 'keep-all'` and `overflowWrap: 'normal' | 'break-word' | 'anywhere'`.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#word-breaking -->

```tsx
const contact = (
    <View className="w-[96pt]">
        <Text className="wrap-anywhere">
            https://example.com/averylongpathwithoutanyseparators
        </Text>
        <Text style={{ overflowWrap: 'break-word' }}>
            averylongmailboxwithoutseparators@example.com
        </Text>
    </View>
)
```

### Truncated text

Long labels, addresses and product names can end with `…` instead of wrapping or leaving their box.

| Utility              | Behavior                                                                                                      |
| -------------------- | ------------------------------------------------------------------------------------------------------------- |
| `truncate`           | Keeps the text on one line and ends it with `…` where it would leave the box                                  |
| `text-ellipsis`      | Ends every line that is too long with `…`; needs `overflow-hidden` or `overflow-clip`, as in CSS              |
| `line-clamp-<lines>` | Keeps that many lines (1 to 1000, also `line-clamp-[12]`) and ends the last one with `…` if more text follows |
| `text-clip`          | Cuts at the edge of the box without `…`                                                                       |
| `line-clamp-none`    | Removes the limit                                                                                             |

- Set the classes on a `Text`, or on a `Cell` or `View` for the text directly in it. With `line-clamp-*`, each of these texts keeps that many lines. In data tables, `cellClassName` and a column's `className` work the same way.
- A table column can be narrower than the text of its truncated cells, so `width: '40mm'` stays 40 mm. No `max-w-0` is needed. Columns with `'min-content'` or `'max-content'` show the whole text. Outside of tables, the rules of CSS apply: a box around the text in a flex row needs `min-w-0`.
- Text is cut in reading order and only between whole characters, including accents, emoji and ligatures. In a right-to-left paragraph, `…` is on the left. At least the first character always stays.
- `…` has the style of the paragraph, not of the nested run it cuts. The clickable area of a link ends with its visible text. Fonts without `…` show three periods.
- `line-clamp-*` follows the other wrapping rules. A single word that is wider than the box is not cut, unless you add `text-ellipsis`, `break-all` or `wrap-anywhere`.
- The PDF contains only the text that shows. Search and copy do not find the rest.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#truncated-text -->

```tsx
import { Cell, Link, Row, Table } from '@rentnerkev/pdf'

const product =
    'Stainless steel hexagon head screw with washer, M8 × 40 mm, pack of 100'

const labels = (
    <View className="flex w-[90mm] flex-col gap-2 text-sm">
        <Table
            columns={[
                { width: '20mm' },
                { width: '40mm' },
                { width: '1fr', align: 'right' },
            ]}
            cellClassName="px-2 py-1"
        >
            <Row className="border-b">
                <Cell>4711</Cell>
                <Cell className="truncate">{product}</Cell>
                <Cell>12.90 €</Cell>
            </Row>
            <Row className="border-b">
                <Cell>4712</Cell>
                <Cell className="line-clamp-2">{product}</Cell>
                <Cell>13.90 €</Cell>
            </Row>
        </Table>
        <Text className="truncate">
            See <Link href="https://example.com/4711">{product}</Link>
        </Text>
    </View>
)
```

### Hyphenation and justification

Lines break greedily at spaces and other opportunities. Three class families (inherited, like their CSS properties) change that:

- `hyphens-auto` hyphenates words with the patterns of the text's `lang` (from the text, a view, a table or cell, or the `Document`). The npm builds embed German, English, Spanish, French and Italian patterns. `en-GB` uses the English (US) patterns. Dutch patterns are in no npm build: they need your own build of the engine with the Rust feature `hyphenation-dutch`. Without patterns for the language the class has no effect and warns `NO_EFFECT`. Soft hyphens (U+00AD, `­` in a JSX string) mark a place to break with a hyphen (`hyphens-manual`, the default). Use `hyphens-none` to disable hyphenation. `break-all` also disables automatic and soft hyphenation. Copied or searched text gives the word without the hyphen. Right-to-left text is not hyphenated.
- `text-justify` expands word spaces on non-final lines. It also distributes space between eligible Chinese and Japanese characters and between dictionary words in Thai.
- `text-pretty` chooses the breaks of the whole paragraph together (Knuth–Plass): even lines, few hyphens, no lonely last word. `text-balance` gives every line of a heading about the same length.

`hyphenation` on the `Document` sets the shortest word to hyphenate, the fewest letters before and after a hyphen, and exceptions. An exception is a whole word with a soft hyphen at each place where it may break; one without soft hyphens never breaks:

<!-- snippet: web/src/tests/docs/usage/styling.tsx#hyphenation -->

```tsx
const letter = (
    <Document
        lang="de"
        hyphenation={{
            minWord: 8,
            minBefore: 3,
            minAfter: 3,
            exceptions: ['Haus\u00ADverwaltungs\u00ADbeirat', 'RentnerPDF'],
        }}
    >
        <Page>
            <Text className="hyphens-auto">
                Der Hausverwaltungsbeirat druckt mit RentnerPDF.
            </Text>
        </Page>
    </Document>
)
```

Typed `style` has `hyphens`, `textAlign: 'justify'` and `textWrapStyle: 'pretty' | 'balance'`.

<!-- snippet: web/src/tests/docs/usage/styling.tsx#line-breaking -->

```tsx
const terms = (
    <View lang="de-DE" className="flex flex-col gap-2 text-sm">
        <Text className="hyphens-auto text-justify">
            Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und
            Leistungen des Abrechnungszeitraums.
        </Text>
        <Text lang="en-GB" className="hyphens-auto text-pretty">
            English text in the same document uses the English patterns.
        </Text>
        <Text className="text-xl font-bold text-balance">
            Bericht über die Prüfung des Jahresabschlusses
        </Text>
        <Text>{'Soft hyphens break here: Liefer\u00ADbedingungen'}</Text>
    </View>
)
```

## PDF/A and attachments

`standard` makes the PDF conform to a PDF/A level (`'pdf-ua-1'` is [accessibility](#accessibility)): the engine writes the sRGB output intent and the conformance level into the metadata and validates the document while writing it. What the standard forbids fails with `STANDARD_VIOLATION` and the path instead of producing an invalid file: a missing `creationDate`, characters no font covers, transparency in PDF/A-1, attachments the level does not allow or without `mimeType` or `description`.

| Part    | `standard`                               | PDF | Notes                                                                                                                                    |
| ------- | ---------------------------------------- | --- | ---------------------------------------------------------------------------------------------------------------------------------------- |
| PDF/A-1 | `'pdf-a-1b'`, `'pdf-a-1a'`               | 1.4 | For archives that require it. No transparency (`opacity-*`, colors with alpha, images with an alpha channel, soft masks), no attachments |
| PDF/A-2 | `'pdf-a-2b'`, `'pdf-a-2u'`, `'pdf-a-2a'` | 1.7 | No attachments: PDF/A-2 allows only PDF/A files, which the engine cannot verify                                                          |
| PDF/A-3 | `'pdf-a-3b'`, `'pdf-a-3u'`, `'pdf-a-3a'` | 1.7 | Attachments of any type; ZUGFeRD and Factur-X invoices                                                                                   |
| PDF/A-4 | `'pdf-a-4'`, `'pdf-a-4f'`, `'pdf-a-4e'`  | 2.0 | `4f` and `4e` allow attachments, `4` does not                                                                                            |

Level `b` keeps the visual appearance; `u` also requires Unicode text for every glyph, so text can be searched and copied (PDF/A-4 always does); `a` also writes a tagged PDF and needs `lang` and alt text like [PDF/UA-1](#accessibility). `pdf-ua-1` combines with the PDF/A-2 and PDF/A-3 levels, for example `standard={['pdf-a-3a', 'pdf-ua-1']}`; PDF/A-1 (PDF 1.4) and PDF/A-4 (PDF 2.0) cannot carry it (`INVALID_DOCUMENT`).

**Letterheads** work in every level with the native engine: it draws the letterhead page again with its own drawing operations (paths, images, shadings, patterns, soft masks, blend modes), so the standard covers it, and writes it once per document. Its text becomes vector outlines: it looks the same but cannot be searched or copied, and in tagged documents it is an artifact. A letterhead whose fonts are not embedded fails with `STANDARD_VIOLATION` at the letterhead: export the stationery with embedded fonts. In PDF/A-1, a letterhead with transparency fails like any other content.

The WebAssembly engine (browsers, Cloudflare Workers, macOS and `backend: 'wasm'`) does not draw letterheads in documents with a `standard`, under any PDF/A level or PDF/UA-1. The redraw would make its module about 3 MB larger, and the PDF writer refuses to embed pages of other PDFs under a standard because it cannot check them, even when the letterhead already conforms. Such a letterhead fails there with `UNSUPPORTED_LETTERHEAD` at its path, for example `pages[0].letterhead`, and the engine never writes the PDF without the requested standard: render these documents with the native engine on a server (Node.js, Bun or Deno on Linux or Windows). Documents without a standard embed letterheads on both engines.

`attachments` embed files, in PDF/A-3, PDF/A-4f, PDF/A-4e or without a standard:

<!-- snippet: web/src/tests/docs/usage/standards.tsx#standards -->

```tsx
const archived = (
    <Document
        title="Annual report 2026"
        lang="en-GB"
        creationDate="2026-12-01T09:30:00+01:00" // PDF/A needs a date
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'revenue.csv',
                src: csv, // bytes, or a string embedded as UTF-8
                mimeType: 'text/csv',
                description: 'Monthly revenue behind the charts',
                relationship: 'Data',
            },
        ]}
    >
        <Page className="p-page">
            <Text role="h1">Annual report 2026</Text>
        </Page>
    </Document>
)
```

`relationship` (`Source`, `Data`, `Alternative`, `Supplement`, `Unspecified`) is written in PDF/A-3 and PDF/A-4. `modificationDate` is optional and defaults to `creationDate`. Attachments are embedded as opaque bytes. Their names have at most 255 bytes and no slashes. `facturX` adds the Factur-X / ZUGFeRD descriptor for attachments supplied by the caller in PDF/A-3. Its invoice attachment needs the MIME type `text/xml` (or `application/xml`) and the relationship `Alternative` (the default for it), `Data` or `Source`; other values fail with `INVALID_DOCUMENT`. The same props work with React and the `document()` factory.

`eInvoice` writes the XML, the attachment and the Factur-X metadata of an [e-invoice](#e-invoices) from one invoice model.

### Custom XMP metadata

`xmp` adds properties of your own namespaces to the XMP metadata, for example the identifiers of a document management system:

<!-- snippet: web/src/tests/docs/usage/standards.tsx#xmp -->

```tsx
const filed = (
    <Document
        title="Letter to Beispiel AG"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-2b"
        xmp={[
            {
                namespace: 'https://example.com/ns/archive/1.0/',
                prefix: 'archive',
                properties: [
                    {
                        name: 'recordId',
                        value: 'R-2026-0042',
                        description: 'The record in the archive',
                    },
                    {
                        name: 'retentionYears',
                        value: 10,
                        description: 'How long the letter is kept',
                    },
                ],
            },
        ]}
    >
        <Page className="p-page">
            <Text>Dear customer,</Text>
        </Page>
    </Document>
)
```

- Values are text, numbers (written as `Integer` when whole, else `Real`), booleans or lists of text (`seq Text`).
- PDF/A-1 to PDF/A-3 need a `description` of every property, which the engine writes to the PDF/A extension schema; a missing one fails with `STANDARD_VIOLATION`. PDF/A-4f and PDF/A-4e get a RELAX NG schema of the described properties as an associated file (`xmp-metadata.rng`).
- The namespaces the engine writes itself (Dublin Core, XMP, Adobe PDF, PDF/A, PDF/UA, Factur-X and the other schemas of the XMP specification) and their prefixes are reserved: use `title`, `author` and the other `Document` props, or `facturX`. Namespaces and prefixes are unique in the document, property names in their schema; prefixes and names are XML names without a colon. Anything else fails with `INVALID_DOCUMENT` and the path.

## E-invoices

RentnerPDF writes electronic invoices of EN 16931 and reads, validates and shows the ones you receive: Factur-X and ZUGFeRD as PDF/A-3 with their XML, and XRechnung and other invoices as XML in CII or UBL 2.1. The functions of this section come from the root entry `@rentnerkev/pdf`. Those for received invoices are [stable](#stable-functions-for-received-invoices), and those that write invoices are [experimental](#experimental-apis). They read and validate with the Rust engine: the native addon in Node.js and Bun, and the WebAssembly module `rentnerpdf_invoice.wasm` elsewhere.

| Task                                       | API                                                                   | Guide                                                                                                              |
| ------------------------------------------ | --------------------------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| Write a Factur-X PDF or an XRechnung       | `createInvoice()`, `<InvoiceDocument>`, `invoiceToXml()`              | [ZUGFeRD recipe](recipes/zugferd.md), [written invoices](#written-invoices)                                        |
| Cancel or correct an invoice               | `createCreditNote()`, `createCorrection()`                            | [Credit notes and corrected invoices](recipes/zugferd.md#credit-notes-and-corrected-invoices)                      |
| Open a received invoice, a PDF or XML      | `openInvoice()`                                                       | [Received invoices](#received-invoices)                                                                            |
| Take the XML out of a received PDF         | `getInvoiceFile()`, and `getInvoiceFile()` of `openPdf()` in browsers | [Uploaded invoices](recipes/zugferd.md#uploaded-invoices)                                                          |
| Read the data of invoice XML               | `readXmlInvoice()`                                                    | [Read invoice XML](#read-invoice-xml)                                                                              |
| Validate invoice XML                       | `validateXmlInvoice()`                                                | [Validate invoice XML](#validate-invoice-xml)                                                                      |
| Store or send the result of the validation | `createXmlInvoiceReport()`                                            | [Validation report](#validation-report)                                                                            |
| Print an invoice that arrived as XML       | `renderXmlInvoice()`                                                  | [Invoices as XML](recipes/zugferd.md#invoices-as-xml)                                                              |
| Show, compare and validate in the browser  | `PdfViewer`                                                           | [Invoice data](#invoice-data), [invoice XML files](#invoice-xml-files), [viewer recipe](recipes/invoice-viewer.md) |

### Received invoices

`openInvoice()` opens an invoice that you received: a Factur-X or ZUGFeRD PDF, or the XML of an XRechnung or another invoice of EN 16931. It takes the `File` of an upload, a `Blob` or bytes. A string is the XML itself, not a path.

<!-- snippet: web/src/tests/docs/usage/received-invoice.ts#open -->

```ts
import { openInvoice } from '@rentnerkev/pdf'

export async function readInvoice(file: File) {
    const received = await openInvoice(file) // a PDF or XML
    if (!received.invoice) return { message: received.message }

    const { valid, errors } = await received.validate()
    return {
        number: received.invoice.number, // 'RE-2026-0042'
        total: received.invoice.totals.payableAmount, // '838.95'
        valid,
        errors,
        report: await received.toReport(), // JSON to store or send
        pdf: await received.toPdf({ locale: 'de' }), // to read and print
    }
}
```

- **`invoice`** has the data with the field names of `createInvoice()`, and also `typeCode`, `profile` and `payee`. Values are text as the XML has them, such as `'838.95'`: nothing is rounded. Dates are `'2026-12-01'` in every syntax, and `text` in `xmlInvoice` has their original characters. A field that is missing or empty is `undefined`, and the groups `seller`, `buyer`, `address`, `tax` and `totals` are always there, so `invoice.seller.address.city` never fails.
- **`validate()`** checks the rules like [`validateXmlInvoice()`](#validate-invoice-xml) and separates `errors` from `warnings`. An invoice also opens if it breaks rules, so validate it before you use its amounts. For the profiles MINIMUM and BASIC WL, which are no complete invoices, `valid` is `false` and `message` says why.
- **`toReport()`** returns the [validation report](#validation-report), and **`toPdf({ locale, engine, signal })`** a [PDF to read and print](recipes/zugferd.md#invoices-as-xml). Both always belong to the invoice that was opened, also if you change its bytes afterwards.
- **`xml`** and **`fileName`** are the original XML and its name, for example to archive the invoice of a PDF. The sender chose the name, so do not use it as a path. For XML without a `File`, pass `openInvoice(xml, { fileName })`.
- **`xmlInvoice`** has everything that [`readXmlInvoice()`](#read-invoice-xml) finds, each value with its line, column and path in the XML, for example for a message about a field.

If the file has no invoice that can be read, the result has a `code` and a `message` in English instead of `invoice`. Nothing is thrown for it:

| `code`           | The file                                                                                                                                   |
| ---------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| `NO_INVOICE`     | A PDF without an electronic invoice, or neither a PDF nor XML                                                                              |
| `UNSUPPORTED`    | XML of another kind or version, such as ZUGFeRD 1.0 or Order-X                                                                             |
| `ENCRYPTED`      | A PDF with a password or restricted permissions                                                                                            |
| `UNREADABLE`     | A damaged PDF, or XML that cannot be read                                                                                                  |
| `LIMIT_EXCEEDED` | A file beyond `limits`, which are those of [`readXmlInvoice()`](#read-invoice-xml), or beyond the [limits of the engine](#resource-limits) |

It works the same in Node.js, Bun, Cloudflare Workers and browsers. On a page, XML loads only the small reader. The PDF engine starts with the first PDF or `toPdf()` in the worker that [`usePdf()`](#live-preview) uses, with the options of [`configurePdf()`](#one-setup-for-all-renders). To show an invoice beside its pages, use [`PdfViewer`](#invoice-data).

The functions behind it are there on their own, too: `getInvoiceFile()`, `readXmlInvoice()`, `validateXmlInvoice()`, `createXmlInvoiceReport()` and `renderXmlInvoice()`.

### E-invoice support

| Invoice                                                                            | Written                                                                                                    | Read and shown           | Validated                                                                                                                                      |
| ---------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------- | ------------------------ | ---------------------------------------------------------------------------------------------------------------------------------------------- |
| EN 16931 in CII, such as Factur-X 1.0 and ZUGFeRD 2.x EN 16931, or in UBL 2.1      | `<InvoiceDocument>` or `eInvoice`; `invoiceToXml()` with `'factur-x'`                                      | Yes                      | Schema structure, syntax binding, business rules and code lists of EN 16931                                                                    |
| XRechnung in CII or UBL 2.1                                                        | `eInvoice` with `profile: 'XRECHNUNG'` (CII); `invoiceToXml()` with `'xrechnung-cii'` or `'xrechnung-ubl'` | Yes                      | As EN 16931, and BR-DE, BR-TMP and the PEPPOL rules of XRechnung 3.0.2; not the extension (BR-DEX) or the Clean Vehicles Directive (BR-DE-CVD) |
| Factur-X and ZUGFeRD BASIC                                                         | No                                                                                                         | Yes                      | As EN 16931, against the full CII schema instead of the narrower one of the profile                                                            |
| Factur-X and ZUGFeRD EXTENDED                                                      | No                                                                                                         | The data of EN 16931     | As EN 16931; the data beyond it against the CII schema only, not against the rules of EXTENDED                                                 |
| Factur-X and ZUGFeRD MINIMUM and BASIC WL                                          | No                                                                                                         | Yes                      | No: `not-validatable`, as these profiles do not conform to EN 16931                                                                            |
| Another specification identifier in CII or UBL 2.1, such as Peppol BIS Billing 3.0 | No                                                                                                         | Yes, with the identifier | As EN 16931; `unchecked` names the unknown specification, whose own rules are not checked                                                      |
| ZUGFeRD 1.0, Order-X and other XML                                                 | No                                                                                                         | No: `unsupported`        | No: `unsupported`                                                                                                                              |

- **Rules:** the rules and code lists depend on the profile. An XRechnung is checked as the KoSIT Validator 1.6.3 does with the XRechnung configuration 3.0.2 (2026-08-31), which contains the CEN validation artefacts 1.3.16 for EN 16931. An XRechnung of an earlier version gets the rules of 3.0.2 too. Every other invoice is checked against the CEN validation artefacts 1.3.17 with the code lists of 2026-11-15. [Validate invoice XML](#validate-invoice-xml) lists where RentnerPDF differs on purpose, such as amounts computed exactly (BR-S-08 and the like).
- **Added and withdrawn codes:** a code that only one of the two releases has is valid only with its rules. The currency STN, the address scheme 9960, the identifier schemes 0249 to 0251 and the VATEX-ES codes are new in 1.3.17 and still errors in an XRechnung. The currency STD, the address schemes 0219 and 0220 and, in CII, the country AN are withdrawn: a received invoice with one of them is invalid, as with the official artefacts, unless it is an XRechnung. In CII, the country SS is valid now (BR-CL-14), and in UBL the note subject codes BAT to BAZ, BBA, BBB, BMF to BMH, CCJ to CCO (BR-CL-08).
- **VAT identifiers in UBL:** the first two characters have to be a country code or EL (BR-CO-09), as in CII before. An identifier `D`, an empty one or one with a leading space breaks this rule since 1.3.17, but not in an XRechnung.
- **CII versions:** the schema structure is that of CII D16B, which the KoSIT configuration uses. BASIC and EXTENDED may also have the elements that ZUGFeRD 2.6 (Factur-X 1.10) takes from newer versions up to D25A-1, such as `ram:ModelID` of an item or further prices with a type code. They are no errors, and `unchecked` names the new elements, whose content is not checked. EN 16931 and XRechnung stay with D16B.
- **Encodings:** UTF-8, UTF-16 and the single-byte encodings of the WHATWG Encoding Standard, by byte order mark or encoding declaration. The multi-byte encodings of Chinese, Japanese and Korean, such as Shift_JIS, are refused as unreadable.
- **In a PDF:** `getInvoiceFile()` and the viewer take the embedded file named `factur-x.xml`, `xrechnung.xml`, `zugferd-invoice.xml` or `order-x.xml`, and without one the first embedded `.xml` file that starts with the root of a CII invoice. UBL in a PDF is found only under one of these names.

What the checks do not cover:

- The validation is a technical check of the XML against these rules. It is not a legal or tax assessment: it does not say whether an invoice meets the obligations of a country or a contract, or whether its VAT treatment is right.
- It checks the XML only: not the PDF/A-3 conformance or the Factur-X metadata of a received PDF, and not whether its pages show the same invoice.
- The [comparison with the pages](#invoice-data) in the viewer is a heuristic: it looks for the main values of the XML in the text of the pages, can miss a value or take one from the wrong place, and cannot compare a scan. It is no part of the validation or of its report.
- The data of EXTENDED beyond EN 16931 is neither shown nor checked against the rules of EXTENDED, and MINIMUM and BASIC WL are not validated.

### Stable functions for received invoices

`openInvoice()`, `getInvoiceFile()`, `readXmlInvoice()`, `validateXmlInvoice()`, `createXmlInvoiceReport()` and `renderXmlInvoice()` are stable APIs with their types: SemVer applies to them in 1.x. Every field, option and status stays, and with it the `formatVersion` 1 of the [validation report](#validation-report).

These changes can come in a minor release, so write your code for them:

- **More to read:** new optional options and new fields of the invoice, the validation and the report.
- **More values:** a `profile`, a `reason` of unreadable XML, or a `code` of `openInvoice()` or in `unchecked` that did not exist before. Give a `switch` over them a `default` branch. The values of `status`, `syntax` and `severity` stay as they are.
- **Newer rules:** the [rules and code lists](#e-invoice-support) follow new releases of the official ones. An invoice can then have other findings, and one that was valid can become invalid or the other way round. `rules` names another version of XRechnung, so ask for `rules.startsWith('XRechnung')`.
- **Texts and looks:** the wording of messages, and the layout and labels of the PDF of `renderXmlInvoice()` and `toPdf()`.

### Written invoices

The functions, components and types that write invoices are [experimental](#experimental-apis) until v1.6.0.

`createInvoice()` calculates an invoice once, and `<InvoiceDocument invoice={invoice} />` is the finished PDF with its XML: a page with a [logo or letterhead and your own texts](recipes/zugferd.md#the-page). For a [layout of your own](recipes/zugferd.md#a-layout-of-your-own), the invoice components show the parts, and `eInvoice={invoice}` on `Document` adds the XML. `invoiceToXml()` writes the XML alone. One `tax` holds for every line without its own, amounts are numbers or decimal strings, and the PDF gets the issue date as its creation date. Lines and the whole invoice can have [discounts and charges, and an invoice a prepaid amount](recipes/zugferd.md#discounts-charges-and-a-down-payment). An invoice can also name its [order, contract, delivery address and article numbers](recipes/zugferd.md#order-delivery-and-item-details), be paid by [SEPA direct debit](recipes/zugferd.md#sepa-direct-debit), show a [QR code for the transfer](recipes/zugferd.md#qr-code-for-the-transfer), and be [cancelled or corrected](recipes/zugferd.md#credit-notes-and-corrected-invoices) with `createCreditNote()` and `createCorrection()`. The [ZUGFeRD recipe](recipes/zugferd.md) shows a complete invoice and [what the components show](recipes/zugferd.md#what-the-components-show).

Before they return it, `invoiceToXml()` and `eInvoice` validate the XML they write with the full rules of [`validateXmlInvoice()`](#validate-invoice-xml) and fail with `INVOICE_INVALID` and the broken rule; `details.validation` is `'basic'` or `'full'` for the check that found it. Wrong values and broken basic rules are [all in one error](recipes/zugferd.md#mistakes-in-an-invoice), each with the path of the input, and `createInvoice(draft, { onError })` gives them to a form without a `try`. Asynchronous outputs such as `render()` load the validation in every runtime; on the native engine it runs off the event loop on the engine's threads, without waiting for the queued renders: while all `threads` render, one more thread validates. Node.js, Bun and Cloudflare Workers also load it for synchronous ones. In a browser, `invoiceToXml()`, `renderSync()` and `renderToIrSync()` check only the basic rules of `validateInvoice()` until `loadInvoiceValidation()` has resolved. [Amounts and validation](recipes/zugferd.md#amounts-and-validation)

### Read invoice XML

[`openInvoice()`](#received-invoices) reads XML and PDFs into plain values. `readXmlInvoice()` reads the XML of an invoice, as a string, a `Uint8Array` or an `ArrayBuffer`, into the invoice data of CII and UBL 2.1: header, parties, delivery, references, lines, allowances and charges, VAT breakdown, totals and payment instructions. The [invoice tab](#invoice-data) of the viewer shows this data. Each value keeps its original text, line, column and path in the XML. The reader refuses document type declarations and stops at limits for the size, depth, elements and attributes of the XML. It decodes bytes in the [encodings](#e-invoice-support) of the support table; XML in another one is unreadable with reason `encoding` and its label in `encoding`.

The reader is part of the Rust engine, so `readXmlInvoice()` returns a promise. Node.js and Bun read with the native addon. Elsewhere the reader loads its own WebAssembly module, `rentnerpdf_invoice.wasm`, on the first call. A Cloudflare Worker bundles it. The viewer's invoice tab brings it through the bundler or loads it from the viewer's `assetBaseUrl`. For other browser code, the [Vite plugin](#browser-assets) serves it. Without the plugin, pass `assetBaseUrl` with a copy of the package's `dist/wasm/pkg/`, as the [browser assets](#browser-assets) describe: `readXmlInvoice(xml, { assetBaseUrl: '/rentnerpdf/' })`.

`renderXmlInvoice(xml, { fileName, locale })` renders the same data as a PDF to read and print. The PDF is a view: it names the XML file with its SHA-256 hash as the original invoice and embeds neither the XML nor e-invoice metadata. The XML file has to be archived as it was received; the PDF does not replace it. [Invoices as XML](recipes/zugferd.md#invoices-as-xml)

### Validate invoice XML

`validateXmlInvoice()` checks the XML of an electronic invoice against the rules of its profile, as the [support table](#e-invoice-support) lists them. It takes the same input, limits and `assetBaseUrl` as `readXmlInvoice()` and reads with the same Rust engine and WebAssembly module. `invoiceToXml()` and `eInvoice` run the same validation on the XML they write. `validateInvoice()` is a different function: it checks a basic set of rules on an `Invoice` object, with the paths of its input.

The result has `status` `valid` or `invalid` and the `findings` in the order of the checks; MINIMUM and BASIC WL are `not-validatable`, other XML `unsupported`, and XML that the reader refuses `unreadable`. Each finding has the identifier of its rule (`BR-CO-10`, `UBL-SR-07`, `BR-DE-15`, or `XSD-MISSING` and the other `XSD-` rules of the schema structure), `error` or `warning`, the business terms such as `BT-106`, a message in English, and the line, column and path of the element. An invoice is valid without errors. At most 1,000 findings are returned; `truncated` tells when more were dropped. Warnings never push out every error: when they fill the list, the last one gives way to the first error, so `status` stays right.

CI compares the validation with the KoSIT Validator, at the [state of the rules](#e-invoice-support), on a corpus of valid and invalid invoices. It differs on purpose:

- It does not warn about elements that EN 16931 does not use (UBL-CR and the warnings of CII-SR), and `unchecked` says so.
- It accepts `EL` as the VAT prefix of Greece in every profile. BR-CO-09 of the CEN artefacts 1.3.17 rejects it, although the text of the rule allows it.
- A UBL tax scheme of VAT without an identifier breaks only UBL-SR-53. The artefacts 1.3.17 report BR-CO-09 besides.
- BASIC and EXTENDED invoices may have the elements of newer [CII versions](#e-invoice-support). KoSIT checks them against D16B and reports schema errors.
- It checks the rules of an invoice with schema errors too; KoSIT stops at the schema.
- The schema structure leaves the formats of texts and URIs and the content of UBL extensions unchecked.
- Newer code lists of the European Commission than those of the [rules](#e-invoice-support) follow with an update of the CEN artefacts and, for XRechnung, of the KoSIT configuration.
- Amounts are computed exactly. KoSIT computes some sums and tolerances in floating point: a VAT breakdown of UBL whose taxable amount is off by exactly 1.00 can pass there and fails here (BR-S-08 and the like), and CII amounts beyond the about 15 significant digits of floating point can fail the rule 08 of their VAT category there, and BR-CO-10 in an XRechnung, although they add up.
- A number has up to 100 digits besides leading and trailing zeros. `xs:decimal` has no such limit, but a longer number is a structure error here (`XSD-VALUE`), and a rule whose calculation needs more digits fails, so that no rule passes on a number that it cannot compute. Tolerances, tax rates and sums add digits, so amounts in calculations are safe up to about 98 digits before the decimal point: a correct line amount of 99 such digits draws the warning PEPPOL-EN16931-R120 here, but not in KoSIT.
- A CII line with more than one VAT entry counts with its first one.

The rules of the VAT categories L (IGIC) and M (IPSI) keep the identifiers of the official artefacts, which differ: BR-AF and BR-AG in an XRechnung, otherwise BR-IG and BR-IP in UBL and the other way round, BR-IP and BR-IG, in CII.

### Validation report

`createXmlInvoiceReport(validation, xml, { fileName })` builds a JSON report of a result of `validateXmlInvoice()`, for example to store it with a received invoice or to send it to the issuer. The viewer's **Download report** saves the same report. Pass the XML that was validated, as a string or as bytes: the report records its size and SHA-256 hash so that it can be matched to its file, and counts a string in UTF-8. The report holds no time, so the same input gives the same report, and `JSON.stringify(report, null, 2)` writes its fields in this order:

| Field             | Content                                                                                                                                                         |
| ----------------- | --------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `format`          | `"rentnerpdf-invoice-validation"`                                                                                                                               |
| `formatVersion`   | `1`. A new field keeps it; a field that is removed or changes its meaning raises it                                                                             |
| `generator`       | `name` `"RentnerPDF"` and the `version` of the package that validated                                                                                           |
| `file`            | The `name` given as `fileName`, or `null`; the `size` in bytes; the `sha256` hash in lowercase hexadecimal digits                                               |
| `status`          | `valid`, `invalid`, `not-validatable`, `unsupported` or `unreadable`, as `validateXmlInvoice()` returns it                                                      |
| `message`         | Why the XML is not validatable or unreadable; otherwise `null`                                                                                                  |
| `syntax`          | `cii`, `ubl-invoice` or `ubl-credit-note`, or `null`                                                                                                            |
| `profile`         | The profile, such as `EN 16931`, `XRECHNUNG` or `MINIMUM`, or `null` for an unknown specification and for XML that is no invoice                                |
| `specificationId` | The specification identifier (BT-24) as written, or `null`                                                                                                      |
| `rules`           | `checked`: `["EN 16931"]`, `["EN 16931", "XRechnung 3.0.2"]` or `[]` where no rules applied; `reference`: the validator and configuration that the rules follow |
| `errors`          | The number of findings with severity `error`                                                                                                                    |
| `warnings`        | The number of findings with severity `warning`                                                                                                                  |
| `truncated`       | `true` if the validation dropped findings after the first 1,000                                                                                                 |
| `unchecked`       | The `code` and `message` of each part that the validation did not check                                                                                         |
| `findings`        | In the order of the checks, each with `rule`, `severity`, `fields`, `line`, `column`, `path` and `message`, as `XmlInvoiceFinding` describes them               |
| `note`            | The same sentences as the tab: a technical check against the rules, not a legal or tax assessment of the invoice                                                |

`rules.reference` names what CI compares the validation with: `"KoSIT Validator 1.6.3, XRechnung configuration 3.0.2 (2026-08-31)"` for an XRechnung and `"KoSIT Validator 1.6.3, CEN validation artefacts 1.3.17"` otherwise. The XML of the [ZUGFeRD recipe](recipes/zugferd.md)'s invoice with an empty invoice number gives:

```json
{
    "format": "rentnerpdf-invoice-validation",
    "formatVersion": 1,
    "generator": { "name": "RentnerPDF", "version": "1.5.0" },
    "file": {
        "name": "factur-x.xml",
        "size": 7229,
        "sha256": "5e69924810255d9c5fc51aae43761b3a7c7948bd5de783ace141a20943964dad"
    },
    "status": "invalid",
    "message": null,
    "syntax": "cii",
    "profile": "EN 16931",
    "specificationId": "urn:cen.eu:en16931:2017",
    "rules": {
        "checked": ["EN 16931"],
        "reference": "KoSIT Validator 1.6.3, CEN validation artefacts 1.3.17"
    },
    "errors": 1,
    "warnings": 0,
    "truncated": false,
    "unchecked": [
        {
            "code": "unused-elements",
            "message": "Elements that EN 16931 does not use get no warnings (UBL-CR and the warnings of CII-SR)."
        }
    ],
    "findings": [
        {
            "rule": "BR-02",
            "severity": "error",
            "fields": ["BT-1"],
            "line": 3,
            "column": 1,
            "path": "/rsm:CrossIndustryInvoice[1]",
            "message": "Add the invoice number (BT-1)."
        }
    ],
    "note": "A technical check of the XML against the rules of EN 16931 and, for XRechnung, of XRechnung 3.0.2. It is not a legal or tax assessment of the invoice."
}
```

The [ZUGFeRD recipe](recipes/zugferd.md#uploaded-invoices) stores such a report on a server.

## Forms and signatures

### Form fields

Fields that the reader of a PDF fills in are components with a `label`. They take part in the layout like a `View`, in columns, grids and table cells, and move to the next page together with their label:

<!-- snippet: web/src/tests/docs/usage/forms.tsx#fields -->

```tsx
import {
    ButtonField,
    CheckboxField,
    Document,
    Page,
    RadioField,
    SelectField,
    TextField,
    View,
} from '@rentnerkev/pdf'

export function Registration({ name }: { name: string }) {
    return (
        <Document title="Registration" lang="en">
            <Page size="A4" className="p-[20mm] text-sm">
                <View className="space-y-4">
                    <View className="grid grid-cols-2 gap-4">
                        <TextField name="name" label="Name" value={name} />
                        <SelectField
                            name="day"
                            label="Day"
                            options={['Monday', 'Tuesday']}
                        />
                    </View>
                    <RadioField
                        name="lunch"
                        label="Lunch"
                        options={['With meat', 'Vegetarian', 'None']}
                        value="Vegetarian"
                    />
                    <TextField name="note" label="Note" multiline rows={5} />
                    <CheckboxField
                        name="terms"
                        label="I accept the terms"
                        required
                    />
                    <ButtonField label="Clear the form" action="reset" />
                </View>
            </Page>
        </Document>
    )
}
```

| Component       | Shows                                     | Props besides `name`, `label`, `required` and `readOnly`                       |
| --------------- | ----------------------------------------- | ------------------------------------------------------------------------------ |
| `TextField`     | A text                                    | `value`, `multiline` with `rows`, `password`, `maxLength`                      |
| `CheckboxField` | A box to tick                             | `checked`                                                                      |
| `RadioField`    | A group of choices to pick one from       | `options`, `value`; or [a single choice](#single-choices)                      |
| `SelectField`   | One of several options, in a list to open | `options`, `value`, `editable` for other values                                |
| `ListField`     | Several options at once                   | `options`, `values`, `multiple`, `rows`                                        |
| `ButtonField`   | Its children, or its `label` without any  | `action="reset"`, or `action="submit"` with `url`; no `required` or `readOnly` |

- **`name`** identifies the value and is unique in the document. A button does not need one. A field in a `<Header>` or `<Footer>` is one field with the same value on every page.
- **`label`** is drawn above the field, and beside a box to tick. It is also what screen readers say and readers show as a hint. The tab key follows the order of your elements.
- **`value`**, `values` or `checked` is what the field holds at first, and what a reset brings back.
- **`options`** are texts, or objects with a `value` for the data and a `label` for the reader.
- **`<Link>`** is the element for a button that opens a page. PDF scripts are not supported.

#### Style fields and labels

<!-- snippet: web/src/tests/docs/usage/forms.tsx#labels -->

```tsx
const fields = (
    <View className="space-y-4">
        <TextField
            name="city"
            label="City"
            className="rounded bg-gray-50"
            classNames={{ root: 'w-1/2', label: 'font-bold text-xs' }}
        />
        <TextField
            name="reference"
            label="Reference"
            className="w-40"
            classNames={{ root: 'flex-row items-baseline gap-2' }}
        />
        <RadioField
            name="size"
            label="Size"
            options={['S', 'M', 'L']}
            className="flex-row gap-4"
        />
        <View className="flex items-baseline gap-2">
            <Text>I order</Text>
            <TextField
                name="pieces"
                label="Pieces"
                hideLabel
                className="w-12"
            />
            <Text>pieces.</Text>
        </View>
    </View>
)
```

- **`className` and `style`** belong to the field itself. Without them, it has a thin gray border and the padding of an input, and a text field is as wide as its container. The text inside takes the font size, color and alignment of the class. `border-0` removes the border. For a group of choices, they belong to the box around the choices: `flex-row` puts them side by side.
- **`classNames`** has classes for the parts around it: `label` for the text of the label, and `root` for the box around both. Its margin, its width and its place in a grid belong to `root`. `flex-row` there puts the label at the side.
- **`hideLabel`** draws no label, for a sentence or a table that already says what the field is. Write the `label` anyway for screen readers.
- Fields have no margin, like all components. `space-y-4` or `gap-4` on the box around them sets the space between them.
- A long label wraps at the width of `root`, not at that of its field. In a grid, `items-end` lines up fields whose labels have a different number of lines.

#### Single choices

For a layout that a group cannot have, such as choices in a table, a `<RadioField>` without `options` is one choice. The choices of a group have the same `name`, each has its own `value` and `label`, and `checked` selects one of them. `groupLabel` tells screen readers what the whole group is about.

#### In PDF readers

What readers do with the fields differs:

- They show a new text in a font of their own.
- A submit button asks for the values in the format of an HTML form. Chrome sends an FDF file instead, and the viewer in Firefox cannot send. Try your form in the readers of your recipients.
- Our [PDF viewer](#pdf-viewer) fills in all fields and reports them with `onFormChange`. A button has no function in it.

**A password field only hides the text on the screen.** Its value is readable in the PDF. To protect it, [encrypt the PDF](#password-and-permissions).

A transform moves a field and changes its size, but does not turn its text. Opacity does not fade a field, because readers draw it above the page. PDF/A and PDF/UA documents cannot have form fields and fail with `STANDARD_VIOLATION`.

#### Fields at a fixed place

`Document.formFields` places fields on a finished page instead, for example on a [letterhead](#page-templates-and-placeholders) with printed lines. They draw no label and take no `rows`, styles or `options` for a group of choices: each choice is a field of its own. In addition, they have the `type` of the field, the `page` of the output from 1 and a `rect` in points from the top left:

<!-- snippet: web/src/tests/docs/usage/forms.tsx#placed -->

```tsx
const placed = (
    <Document
        formFields={[
            {
                type: 'text',
                name: 'signature-place',
                label: 'Place',
                page: 1,
                rect: { x: 40, y: 700, width: 180, height: 18 },
            },
        ]}
    >
        <Page size="A4" />
    </Document>
)
```

In the tab order, they follow the other fields of their page.

### Signatures

Use `signGeneratedPdf()` from `@rentnerkev/pdf/signing` to append an invisible PAdES B-B or B-T approval signature to a fresh, unencrypted regular PDF. Install the optional peers `@libpdf/core@0.5.4` and `pkijs@4.0.1` and supply the external digest signer. B-T also requires `tsa`, an RFC 3161 timestamp authority and its trusted certificates.

## Export pages of a PDF

`exportPages()` writes a new PDF with selected pages of an existing one. The list names the pages in their new order, as an index, as `{ pageIndex }` or as a range `{ from, to }` that includes both ends. `rotate` turns pages clockwise by 90, 180 or 270 degrees, in addition to the rotation they have. Each page can appear once.

<!-- snippet: web/src/tests/docs/usage/page-export.ts#export -->

```ts
import { readFile } from 'node:fs/promises'
import { exportPages } from '@rentnerkev/pdf'

const report = await readFile('report.pdf')

// Page indices count from 0: the fourth page turned to the right, then the
// first three pages.
export const pdf: Uint8Array = await exportPages(report, {
    pages: [
        { pageIndex: 3, rotate: 90 },
        { from: 0, to: 2 },
    ],
})
```

`engine.exportPages()` does the same with the limits and threads of [your engine](#engine), and the worker engine of `createWorkerEngine()` has the method too. All of them take a `signal`. The source arrives as bytes and stays unchanged. Readers can select, reorder and turn pages themselves [in the PDF viewer](#export-pages-from-the-viewer).

The pages keep their content, fonts and images as they are stored in the source, so text stays selectable and graphics stay vectors. Page sizes, crop boxes and annotations stay as well. The rest of the document follows these rules:

| Part of the source                       | In the new PDF                                                                                                                                           |
| ---------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Links and bookmarks to exported pages    | Lead to the new place of the page; named destinations become explicit ones                                                                               |
| Links and bookmarks to omitted pages     | Removed; the text under a link stays. A bookmark with children that still lead somewhere stays as a heading                                              |
| Web links                                | Kept                                                                                                                                                     |
| Form fields                              | A field with a box on an exported page keeps its name, value and appearance; other fields and XFA forms are removed                                      |
| Signatures                               | A signature covers the bytes of the whole source and cannot survive an export. A signed field becomes a picture of its appearance, an unsigned one stays |
| Layers                                   | Kept with their default visibility                                                                                                                       |
| Title, author and other document details | Kept                                                                                                                                                     |
| Standards                                | The export claims none: tags and XMP metadata are not carried over                                                                                       |
| Attachments                              | Not carried over: neither files of the document, such as the invoice data of a Factur-X file, nor files and media attached to a page                     |
| Arrangement of the pages, sidebar        | Kept, as far as the new PDF has bookmarks                                                                                                                |
| Page labels, opening actions             | Not carried over                                                                                                                                         |
| Scripts                                  | Those of form fields, links and other annotations stay with them. Those of the document and its pages are not carried over, even if a field calls them   |
| Encrypted files                          | Refused with `UNSUPPORTED_PDF`, with or without a password, so an export cannot bypass the restrictions of the file                                      |

The export leaves out everything that belongs only to omitted pages. Pages can share one list of fonts and images, from which the export takes the entries that the exported pages name. If the content of a page cannot be decoded, its list stays complete and can include images of omitted pages. Do not rely on an export alone to remove confidential content from a file.

A page the source does not have, a page listed twice and an empty list reject with `INVALID_PAGE_SELECTION`. `error.path` names the entry:

<!-- snippet: web/src/tests/docs/usage/page-export.ts#errors -->

```ts
import { RentnerPdfError } from '@rentnerkev/pdf'

export let problem = ''
try {
    await exportPages(report, { pages: [0, 12] })
} catch (error) {
    // 'INVALID_PAGE_SELECTION at pages[1]'
    if (error instanceof RentnerPdfError)
        problem = `${error.code} at ${error.path}`
}
```

A damaged file rejects with `UNSUPPORTED_PDF`. The [limits](#resource-limits) `maxAssetBytes`, `maxPages` and `maxLetterheadParseBytes` apply to the size of the source, the number of exported pages and the work of reading and copying them.

## Merge PDFs

`mergePdfs()` writes a new PDF with the pages of several others in the order of the list. An entry is the bytes of a file, or an object with the bytes as `pdf` and a selection of `pages` like that of [`exportPages()`](#export-pages-of-a-pdf).

<!-- snippet: web/src/tests/docs/usage/merge-pdfs.ts#merge -->

```ts
import { readFile } from 'node:fs/promises'
import { mergePdfs } from '@rentnerkev/pdf'

const [letter, report] = await Promise.all([
    readFile('letter.pdf'),
    readFile('report.pdf'),
])

// The whole letter, then the first three pages of the report.
export const pdf: Uint8Array = await mergePdfs([
    letter,
    { pdf: report, pages: [{ from: 0, to: 2 }] },
])
```

`engine.mergePdfs()` and the worker engine of `createWorkerEngine()` have the method too. All of them take a `signal` as an option. Readers can merge files themselves [in the PDF viewer](#export-pages-from-the-viewer).

The rules of the [page export](#export-pages-of-a-pdf) apply to every file. In addition, the new PDF joins what the files have of their own:

| Part of the sources                 | In the new PDF                                                                                                                                                       |
| ----------------------------------- | -------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Links                               | Stay inside their file. They lead to the new place of the page                                                                                                       |
| Bookmarks                           | Those of all files in one list, in the order of the files                                                                                                            |
| Form fields with the same name      | Stay separate fields with their own values. The ones of later files get a number: `city` becomes `city_2`. Fields inside a group get a new name for the group        |
| Buttons that reset or submit a form | Apply to the fields of their own file. A button that submits the whole PDF is removed                                                                                |
| Scripts in fields                   | Kept, but a script that names a field does not follow a new name                                                                                                     |
| Signatures                          | As in a page export, a signature that was signed stays as a picture, because the new file is not the one that was signed. Empty signature fields can still be signed |
| Layers                              | Kept with the visibility they have in their file                                                                                                                     |
| Title, author and other details     | Those of the first file. It also decides how viewers open the PDF                                                                                                    |
| Language, base address of web links | Kept if all files have the same                                                                                                                                      |
| Output intents for printing         | Not carried over, because each describes the colors of its own file                                                                                                  |

A file can appear several times, for example as a separator page or to place another file between its pages. The same bytes count as one document, so links between its parts still work and its fonts are stored once. If a page repeats, the new PDF gets a second copy of it.

Errors have the codes of `exportPages()`. `error.path` names the file, such as `sources[1]`, or the entry of its selection, such as `sources[1].pages[0]`. The limits apply to all files together. To merge many or large files, raise `maxAssetBytes` and `maxLetterheadParseBytes` of your engine.

## Password and permissions

`encryption` protects a PDF with a password. Its text, images, fonts, attachments, form fields, bookmarks and metadata are encrypted with AES-256:

<!-- snippet: web/src/tests/docs/usage/encryption.tsx#password -->

```tsx
import { createEngine, Document, Page, Text } from '@rentnerkev/pdf'

const engine = await createEngine()

export function payslipPdf(employee: { name: string; pdfPassword: string }) {
    return engine.render(
        <Document title="Payslip">
            <Page size="A4" className="p-page">
                <Text>{employee.name}</Text>
            </Page>
        </Document>,
        { encryption: { userPassword: employee.pdfPassword } },
    )
}
```

- **`userPassword`** opens the PDF. Without this password, nobody can read the content.
- **`ownerPassword`** opens it as well, with all permissions. Without one, the user password does that.
- **`permissions`** names what readers should not allow with the user password, or without a password if there is no `userPassword`. Everything that you do not name is allowed, except that `fillForms` follows `annotate` and `assemble` follows `modify`: with `annotate: false`, readers refuse to fill in forms as well, unless you set `fillForms: true`.

**Permissions are only a request.** The program that opens a PDF has the whole content, and nothing but its good will keeps it from copying or printing. Only a `userPassword` keeps content secret. To show that nobody changed a PDF, [sign](#forms-and-signatures) it instead.

The option is part of `render()`, `renderDetailed()`, `renderSync()`, `renderToStream()`, `renderMany()`, `renderToPdf()` and `pdfResponse(request, document, options)`, on the native and the WebAssembly engine. The engine of `createWorkerEngine()` takes it in `render()` and `renderDetailed()`; it has no `renderSync()`. `exportPages()` and `mergePdfs()` take it on every engine, also in the worker, which protects a PDF that you already have:

<!-- snippet: web/src/tests/docs/usage/encryption.tsx#permissions -->

```tsx
import { mergePdfs } from '@rentnerkev/pdf'

/** Everybody can open the offer; readers are asked not to let them copy it. */
export function readOnly(pdf: Uint8Array, ownerPassword: string) {
    return mergePdfs([pdf], {
        encryption: {
            ownerPassword,
            permissions: { copy: false, modify: false, annotate: false },
        },
    })
}
```

| Permission  | What `false` asks readers to refuse                                                           |
| ----------- | --------------------------------------------------------------------------------------------- |
| `print`     | Printing. `'low-resolution'` allows only a print of low quality                               |
| `copy`      | Copying text and images. Screen readers can still read the text                               |
| `modify`    | Changing the content, and, unless `assemble` is `true`, inserting, deleting and turning pages |
| `annotate`  | Adding and changing comments, and, unless `fillForms` is `true`, filling in form fields       |
| `fillForms` | Filling in form fields. It follows `annotate`, and `false` needs `annotate: false`            |
| `assemble`  | Inserting, deleting and turning pages. It follows `modify`, and `false` needs `modify: false` |

- `permissions` that forbid something need an `ownerPassword` that differs from the `userPassword`. Otherwise the password for opening the PDF would also lift them.
- A password has at most 127 bytes in UTF-8. Umlauts, accents and other scripts work, no matter how a keyboard composes them. Wrong options fail with a `TypeError` that never contains the password.
- A short password can be guessed on another computer, as often as an attacker wants. Use a long one, and send it on another way than the PDF.
- [PDF/A](#pdfa-and-attachments) forbids encryption, and with it ZUGFeRD and Factur-X. A document with such a `standard` or with `eInvoice` fails with `STANDARD_VIOLATION` before it renders. PDF/UA allows it.
- Every file gets random keys of its own, so the same document has other bytes each time. Without `encryption`, the output stays the same as before.
- Files with AES-256 open in Acrobat since version X from 2010 and in the PDF viewers of Chrome, Edge and Firefox, but not in very old programs. Weaker kinds of encryption are not offered.
- `exportPages()`, `mergePdfs()`, `getInvoiceFile()` and `signGeneratedPdf()` refuse encrypted PDFs, also your own. Protect a PDF in the last step. An encrypted PDF cannot be signed with this package.
- The [PDF viewer](#pdf-viewer) asks for the password, or takes it as `password`, and so does [`openPdf()`](#pdfs-with-a-password). It does not enforce the permissions.

## Accessibility

`tagged` on `Document` writes a structure tree, so screen readers, reflow and text export follow headings, lists and tables in reading order. `standard="pdf-ua-1"` also makes the file a PDF/UA-1 document (ISO 14289-1): tagged, with the title in the viewer's title bar and the PDF/UA identification in its metadata.

<!-- snippet: web/src/tests/docs/usage/accessibility.tsx#tagged -->

```tsx
import {
    Cell,
    Document,
    Footer,
    Image,
    List,
    ListItem,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
} from '@rentnerkev/pdf'

const report = (
    <Document title="Annual report" lang="en" standard="pdf-ua-1">
        <Page className="p-page">
            <Text role="h1">Annual report</Text>
            <Text>Revenue grew in every region.</Text>
            <Svg src={chart} alt="Bar chart: revenue rose each quarter" />
            <Image src={logo} alt="" className="w-16" />
            <List>
                <ListItem>The north opened two sites.</ListItem>
                <ListItem>The south has a new partner.</ListItem>
            </List>
            <Table>
                <Row header>
                    <Cell>Region</Cell>
                    <Cell>Revenue</Cell>
                </Row>
                <Row>
                    <Cell role="th">North</Cell>
                    <Cell>1,200 €</Cell>
                </Row>
            </Table>
            <Text lang="de">Vielen Dank.</Text>
            <Footer className="text-xs">
                <Text>
                    Page <PageNumber />
                </Text>
            </Footer>
        </Page>
    </Document>
)
```

- **Reading order** is the order of your elements, not where they end up on the page (`order-*`, absolute positioning). A paragraph or table that continues on the next page stays one element.
- **Roles:** an outer `Text` is a paragraph unless its `role` says `h1`–`h6`, `caption`, `blockquote`, `code`, `listitem`, `label`, `note`, `reference` or `formula`; a `View` has no element of its own unless its `role` is `section`, `article`, `part`, `div`, `blockquote`, `figure` or `formula` (with `alt`), `list`, `listitem`, `toc`, `tocitem` or a text role. In a paragraph, `strong`, `em`, `code` and links are elements too. Unknown roles are `UNKNOWN_ROLE` warnings.
- **Lists:** the markers of a [list](#lists) are the labels of its items, and the kind of marker says how the list is numbered. With markers of your own (`<Text role="label">`), the labels say it.
- **Images and SVGs** are figures and need `alt`. `alt=""` or `role="artifact"` marks decoration. A missing `alt` is a `MISSING_ALT_TEXT` warning, an `INVALID_DOCUMENT` error in strict mode and a `STANDARD_VIOLATION` in PDF/UA-1. A `View role="figure" alt="…"` describes a chart built from several elements.
- **Tables:** header rows hold column headers; `<Cell role="th">` in a body row is a row header. `scope="col" | "row" | "both"` overrides that. `role="presentation"` on a `Table` that only arranges content leaves the table structure out.
- **Artifacts:** headers, footers and their page numbers, page backgrounds, borders and backgrounds of boxes, text decoration lines, header rows repeated on later pages and running totals are left out of the structure, as is anything with `role="artifact"`.
- **Links** are described by their text (or the `alt` of their images); **`lang`** on any node marks text in another language. A `lang` that is not a BCP 47 tag like `de-DE` is an `INVALID_VALUE` warning and left out, so the enclosing language applies.
- **PDF/UA-1 needs** `title`, `lang`, alt text for every image that is not decorative and fonts that have every character. The PDF/A `a` levels (`pdf-a-1a`, `pdf-a-2a`, `pdf-a-3a`) imply `tagged` and need the same except the title. Letterheads are drawn again as artifacts. CI validates the output with veraPDF.

## Browser preview

`<PdfPreview>` from `@rentnerkev/pdf/react` shows a document while someone edits it: a [live preview](#live-preview) with pages from the browser or from your server. `<PdfDownload>` is a [button that saves a document](#pdf-files-in-the-page) without a server. [`PdfViewer`](#pdf-viewer) shows finished PDFs. The [Next.js example](../examples/nextjs/README.md) and the [TanStack Start example](../examples/tanstack-start/README.md) are apps with all of them that you can run.

These previews, `<PdfDownload>` and the render worker are [experimental](#experimental-apis) until v1.6.0; `PdfViewer` is stable. The worker functions come from `@rentnerkev/pdf`. `usePdf()`, `<PdfPreview>` and `<PdfDownload>` come from `@rentnerkev/pdf/react`, because they need React and the root does not import it. A worker engine reports its engine's version in `version`, like `Engine.version`.

### Live preview

`<PdfPreview>` shows the pages of a document while its data changes and draws them on a canvas. Lines, glyphs and page breaks come from the engine, so they are those of the PDF.

Write the document with the components of `@rentnerkev/pdf/react`. The preview, a download and your server use the same component:

<!-- snippet: web/src/tests/docs/usage/preview/invoice.tsx#invoice -->

```tsx
import { Document, Page, Text } from '@rentnerkev/pdf/react'

export interface Draft {
    readonly number: string
    readonly customer: string
}

export function Invoice({ number, customer }: Draft) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <Text role="h1" className="text-2xl font-bold">
                    Invoice {number}
                </Text>
                <Text id="customer">Customer: {customer}</Text>
            </Page>
        </Document>
    )
}
```

With `document`, the page renders it itself:

<!-- snippet: web/src/tests/docs/usage/preview/preview.tsx#preview -->

```tsx
import { PdfPreview } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

// The pages follow every change of the draft.
export function InvoicePreview({
    draft,
    focusField,
}: {
    draft: Draft
    focusField: (id: string | undefined) => void
}) {
    return (
        <PdfPreview
            document={<Invoice {...draft} />}
            onElementClick={({ id }) => focusField(id)}
            toolbar
            fileName={`invoice-${draft.number}.pdf`}
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
            error={(error) => <p role="alert">{String(error)}</p>}
        />
    )
}
```

React renders the components on the page, and the WebAssembly engine lays out the pages in a Web Worker, so typing stays smooth and the draft never leaves the browser. The worker comes with the package. The [files it loads](#browser-assets) come from the Vite plugin or from Next.js.

With `input` and `render`, your server renders the pages with the native engine. The browser gets them in a compact form and loads no WebAssembly:

<!-- snippet: web/src/tests/docs/usage/preview/live-preview.tsx#live -->

```tsx
import { PdfPreview } from '@rentnerkev/pdf/react'
import type { Draft } from './invoice.tsx'

// `input` is the data of the document. The pages follow every change of it.
export function ServerPreview({ draft }: { draft: Draft }) {
    return (
        <PdfPreview
            input={draft}
            render="/api/invoice-preview"
            toolbar
            className="h-full w-full"
            fallback={<p>Rendering …</p>}
        />
    )
}
```

The route gets `input` and returns the document. The input comes from the browser, so a `schema` checks it first, for example one of [Zod](https://zod.dev): `z.object({ number: z.string(), customer: z.string() })`.

<!-- snippet: web/src/tests/docs/usage/preview/preview-route.tsx#route -->

```tsx
import { previewResponse } from '@rentnerkev/pdf/react'
import { Invoice } from './invoice.tsx'
import { invoiceDraft } from './invoice-draft.ts'

// Check the session here, as in the route of the PDF.
export function POST(request: Request): Promise<Response> {
    return previewResponse(request, (draft) => <Invoice {...draft} />, {
        schema: invoiceDraft,
    })
}
```

For documents of the [own JSX runtime](#own-jsx-runtime) and the [factories](#factories), take `previewResponse()` from `@rentnerkev/pdf`. On a page, `<PdfPreview document>` takes them as they are.

`render` can also be a function, for example for own headers:

<!-- snippet: web/src/tests/docs/usage/preview/live-preview.tsx#request -->

```tsx
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'

// What the URL does, with an own header.
export function fetchPreview(
    draft: Draft,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'x-tenant': 'example' },
        body: JSON.stringify({ input: draft, request }),
        signal,
    })
}
```

A server without a web standard `Request`, such as Express, reads this body itself, checks `input` and sends the bytes of `renderToPreview(<Invoice {...input} />, { request, signal })` from `@rentnerkev/pdf/react`. For the other documents, they come from `renderPreview()` of `@rentnerkev/pdf`.

Both forms have the same properties:

- **Updates:** a change of `document` or `input` renders at once, without a delay. Up to three requests to a server overlap, an engine on the page gets one at a time, and the newest document always wins, also if an older one still waits for its data. The current pages stay visible until the next ones are drawn.
- **Errors:** `fallback` shows until the first pages are there. If their render fails, `error` takes its place, a node or a function of the error, until a render succeeds; without `error`, `fallback` stays. Once there are pages, they stay after an error. `onError` gets every error, also a later one, for example to show it next to the pages. Without `error` and `onError`, errors go to the console. After three errors in a row, the next try waits until the document has not changed for a second.
- **`document`:** a missing document, `null` or `undefined`, shows `fallback`. A new element with the same content renders nothing: components compare by their props, and props like `input` below. A function in the props compares by its identity, so define it outside of your component or with `useCallback()`.
- **Components on the page:** the document renders on its own, not inside of your page, so it does not see the context of the page. Pass what it needs as props, or put the provider around the document: `document={<Theme value={theme}><Invoice {...draft} /></Theme>}`. If the page has a provider of the same context, React writes "Detected multiple renderers concurrently rendering the same context provider" to the console during development. Both still get their own values. Everything else works as with [`renderToPdf()`](#react), and an error in a component has its `componentStack`.
- **`input` and `render`:** everything the document shows belongs in `input`. Plain objects, arrays, dates and bytes are compared by their content, other objects by identity. Another URL renders again, another `render` function alone does not.
- **JSON:** a URL gets `input` as JSON, so dates arrive as text such as `2026-12-01T00:00:00.000Z`. A value that JSON does not have, such as bytes, a `Map`, a `bigint` or `NaN`, is an error for `onError` that names its field. Pass a function to send it in your own way.
- **Position:** the visible page, scroll position, zoom and search stay when the document changes. If the visible page disappears, the preview shows the last one that is left.
- **Size of the answers:** `request` names the visible pages and the content the preview already has, so the engine sends only what changed. Pages of a long document follow when the reader scrolls to them.
- **Clicks:** `onElementClick` reports elements with an `id`, a `dataset` or `data-*` attributes: their `id`, their `dataset` with values as text, the page and the box. An element that continues on another page can be chosen on both. The elements are also buttons for the keyboard and screen readers. `data-*` attributes never reach the PDF.
- **Toolbar:** `toolbar` and `sidebar` add those of the [PDF viewer](#pdf-viewer) and load on demand. Text selection, links, search, printing and downloads work as in the viewer. A download or print renders the PDF of the pages on the screen.
- **Zoom:** without a zoom, the first page fills the width up to 100 %, with `initialScale="page-width"` at any zoom up to 400 %. `scale` and `onScaleChange` set and report it as in the [viewer](#control-the-viewer-from-your-app).
- **Language:** `language` sets that of the texts and accessible names, as in the [viewer](#language-of-the-viewer).
- **Form fields** appear with their values, but you cannot fill them in. A letterhead is a picture: its text cannot be selected or found.
- **PDF instead of pages:** the component shows the PDF in the browser's own viewer, in an `<iframe>`, when the engine has a version with another preview format, when it cannot draw a letterhead, or when the route returns a PDF.
- **Standards:** the rules of PDF/A and PDF/UA are checked when you export the PDF, not in the preview.
- **`previewResponse(request, document, options)`:** `document` can be `async`, and a `Response` that it returns is the answer. A body that is no request of a preview gets the status 400, one above 4 MiB gets 413. `options` takes `schema`, and `engine`, `timeoutMs` and own `headers` as for [`pdfResponse()`](#pdf-responses). When the browser no longer needs an answer, the render stops, without an error for your log. A failed render rejects, so the framework answers with its error page.
- **`schema`:** a schema of any library that follows [Standard Schema](https://standardschema.dev), such as Zod, Valibot and ArkType. `document` gets the value that the schema returns, with its type: `z.coerce.date()` makes a `Date` of the text that JSON carries. Input that does not match gets the status 400, and `document` does not run. The answer names the fields, such as `items[0].price`, and `<PdfPreview>` passes it on in its error. The messages of the schema stay out, because they can repeat what somebody typed. Without a `schema`, `input` is `unknown`: check it in `document` and return a `Response` of your own.
- **Development:** with the [Vite plugin](#browser-assets), the open page of `vite dev` follows the document itself. After a change of its components, tokens or data, the preview renders again and a `PdfViewer` loads its URL again, without a reload of the page, so typed text stays. The viewer opens the PDF anew, without the entries in its form fields and your annotations. Files that the server opens on its own, such as a logo read with `readFile()`, need a reload, and a PDF that your route lets the browser cache stays until it expires. Builds do not change.
- **Your route** runs the same engine work as a PDF route. Protect it with the same session, validation and [resource limits](#resource-limits). Typing sends a request per change, so the route needs a higher rate limit than an export.
- **Personal data:** the route receives every draft, also before the user saves it. `previewResponse()` answers with `cache-control: no-store` unless your `headers` say something else. It logs nothing, except [warnings](#warnings-in-the-console-and-onwarning) during development. A `Response` of your own goes out as it is, so set `cache-control: no-store` on one that repeats the draft. Keep request bodies out of your own logs and caches. With `document`, the draft stays in the browser.

### PDF viewer

`PdfViewer` from `@rentnerkev/pdf/viewer` shows a PDF or a RentnerPDF document on a canvas. `openPdf()` from `@rentnerkev/pdf/viewer/core` does so without React. A `document` source accepts the `fonts`, `defaultFont` and `fontFallback` of the [engine options](#engine), also for printing and downloading:

<!-- snippet: web/src/tests/docs/usage/preview/live-preview.tsx#viewer -->

```tsx
import { document, page, text } from '@rentnerkev/pdf'
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useMemo } from 'react'

function invoiceDocument(draft: Draft) {
    return document({ title: `Invoice ${draft.number}`, lang: 'en' }, [
        page({ className: 'p-page' }, [text({}, draft.customer)]),
    ])
}

export function InvoiceViewer({
    draft,
    fonts,
}: {
    draft: Draft
    fonts: readonly Uint8Array[]
}) {
    const source = useMemo<PdfSource>(
        () => ({ document: invoiceDocument(draft), fonts, defaultFont: false }),
        [draft, fonts],
    )
    return <PdfViewer source={source} className="h-full w-full" />
}
```

When the document changes, its current pages stay visible and keep their position until the new ones are ready.

Without `initialScale`, the first page fills the width of the viewer up to 100 %. `initialScale="page-width"` fills it at any zoom up to 400 %, for example in a wide window, and a number from `0.25` to `4` starts at that zoom. A page that fills the width follows it until the reader zooms.

A PDF can say [how it wants to be opened](#how-the-pdf-opens): with which page, zoom, arrangement and tab of the sidebar. The viewer follows it where your app does not decide itself with `page`, `scale`, `initialScale`, `initialPageMode` or `sidebar`. In a viewer that is narrower than 560 pixels, the sidebar stays closed. `initialView={false}` ignores what the PDF says; a viewer that shows many files one after the other then keeps its zoom and arrangement.

PDFs may use the 14 standard fonts (Helvetica, Times, Courier with their bold and italic styles, Symbol and ZapfDingbats) without embedding them, as PDFKit and React-PDF do with their default Helvetica. The viewer draws such text with the Foxit fonts of PDFium, which have the same metrics. It loads them from `dist/fonts/` of the package, about 15 to 30 KB per style, only when a page uses them; fonts that a PDF only names, such as Arial, take the closest of them, and Symbol under names such as `SymbolMT` takes the Symbol font. Text in a font whose file cannot load stays hidden: the viewer warns once and does not ask for the file again while it shows the PDF. Apps that copy `dist/fonts/` for an `assetBaseUrl` ([browser assets](#browser-assets)) copy them with it.

#### Load the viewer ahead

The first PDF needs the code of the viewer, its worker and the WebAssembly engine, about 0.4 MB compressed. `preloadPdfViewer()` starts the worker, the engine and the PDF before the viewer is there, for example when the pointer is over a link:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-preload.tsx#viewer-preload -->

```tsx
import { preloadPdfViewer } from '@rentnerkev/pdf/viewer'

export function InvoiceLink({ number }: { number: string }) {
    function preload() {
        preloadPdfViewer(`/files/${number}.pdf`)
    }
    return (
        <a
            href={`/invoices/${number}`}
            onPointerEnter={preload}
            onFocus={preload}
        >
            Invoice {number}
        </a>
    )
}
```

With a router, call it in the loader of the route, such as `loader: () => preloadPdfViewer('/invoice.pdf')` in TanStack Router: the engine and the PDF then load at the same time as the code of the page. This works for navigation within the page; a link that loads a new page starts over.

- `PdfViewer` and `openPdf()` take over what has arrived if they open the same URL with the same `assetBaseUrl` and `rangeRequests`, which `preloadPdfViewer(url, { … })` accepts as well. Without a URL, it prepares the viewer for any PDF.
- It returns at once and never fails: the viewer loads again what is missing and reports the error. On a server, it does nothing.
- One worker and the start of one PDF wait for a viewer, for up to 30 seconds. The engine stays for the lifetime of the page.
- The viewer shows the PDF as the server sent it to the call. If the user can sign out or change the account without loading a new page, pass a `signal` and abort it then: it drops the PDF that waits, and the next viewer sends its own request.
- It adds about 7 KB (minified) to the bundle that calls it, not the viewer. `@rentnerkev/pdf/viewer/core` exports it too.
- `{ document }` sources use another engine, which it does not load.

A page that shows a PDF as soon as it opens can name the engine in its `<head>`. The browser then requests it together with the scripts instead of after them:

```html
<link
    rel="preload"
    href="/rentnerpdf/wasm/pkg/rentnerpdf_viewer.wasm"
    as="fetch"
    type="application/wasm"
    crossorigin
/>
```

The path is that of an app with `assetBaseUrl="/rentnerpdf/"`. In a Vite app without one, `import engineUrl from '@rentnerkev/pdf/viewer/wasm-binary?url'` is the URL of the file that the viewer loads, for example for the `head` of a route in TanStack Start. Add the hint only to pages that show a PDF at once: the browser loads the file in any case.

The viewer loads three parts of the engine only when a PDF needs them: the decoders for JPEG 2000 and JBIG2 images, which some scanners write, about 0.1 MB, the decryption of PDFs with a password, also about 0.1 MB, and the writer for form values, highlights and comments, about 0.3 MB. The decryption loads as soon as the viewer finds that a PDF is encrypted. A PDF that only has an owner password opens without a prompt, and the viewer does not apply its restrictions on printing and copying. The writer loads once a page with form fields is on screen or the first highlight or comment is added, so it is there when the user saves. Apps with an `assetBaseUrl` serve them with the other files in `dist/wasm/pkg/` ([browser assets](#browser-assets)). Keep the files available, and the token of a signed `assetBaseUrl` valid, for as long as a viewer can be open: it also loads fonts on demand. A page whose images need a missing decoder fails with `INCOMPLETE_RENDER`; a new `assetBaseUrl` opens the PDF again.

The viewer lays out a RentnerPDF document itself (`<PdfViewer document>`), and the text of some form values. With Thai, Lao, Khmer or Myanmar text, it loads the dictionary of the script from the same folder, so the lines break as in the PDF. Without the file, it shows an error that names it.

#### PDFs with a password

`PdfViewer` asks for the password itself, or takes it as `password`. In your own code, `openPdf()` takes `password` and tells `onError` if the PDF does not open. It then returns `undefined`, so a wrong password needs no `try`:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-password.ts#password -->

```ts
import { openPdf } from '@rentnerkev/pdf/viewer/core'

const messages: Record<string, string> = {
    PASSWORD_REQUIRED: 'This PDF needs a password.',
    INCORRECT_PASSWORD: 'The password is wrong.',
}

export async function pageCountOf(file: File, password?: string) {
    const pdf = await openPdf(file, {
        password,
        onError: ({ code }) =>
            showMessage(messages[code] ?? 'The file cannot be opened.'),
    })
    if (!pdf) return
    const { pageCount } = pdf
    pdf.close()
    return pageCount
}
```

`onPassword` asks for the password only when the PDF needs one, and again after a wrong one:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-password.ts#ask -->

```ts
export function openAndAsk(file: File): Promise<PdfViewerDocument | undefined> {
    return openPdf(file, {
        onPassword: (incorrect) =>
            askForPassword(incorrect ? 'Wrong. Try again:' : 'Password:'),
        onError: (error) => showMessage(error.message),
    })
}
```

| `error.code`                                    | When                                                      |
| ----------------------------------------------- | --------------------------------------------------------- |
| `PASSWORD_REQUIRED`                             | The PDF needs a password, and there was none              |
| `INCORRECT_PASSWORD`                            | The password is wrong                                     |
| `INVALID_DOCUMENT`                              | The file is no PDF, or the URL has none                   |
| The other codes of [`RentnerPdfError`](#errors) | For example `LIMIT_EXCEEDED` for a file that is too large |

- If `onPassword` returns `null`, for example because somebody closed your dialog, opening ends. After 100 wrong passwords, it ends with `INCORRECT_PASSWORD`.
- `onError` is only for problems. After a `null` or your own `signal`, `openPdf()` returns `undefined` without calling it.
- Without `onError`, `openPdf()` throws the same errors. Those for the password are a `PdfPasswordError`.
- A PDF that has only an owner password opens without one.

#### Text in form fields

Readers can fill in the text fields, checkboxes, radio buttons and lists of a PDF. The printed and downloaded file contains the values and shows them in every PDF reader, in the size, color and alignment of the field. In `onFormChange` and `formValues`, a list with several values is a text with one value per line, and a password is plain text. The text uses the fonts in the PDF and the bundled Noto Sans, which covers Latin, Greek and Cyrillic. For other scripts, such as Arabic, Hebrew or Devanagari, pass font files as `formFonts`:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-forms.tsx#viewer-forms -->

```tsx
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'

export function ApplicationForm({
    source,
    arabic,
}: {
    source: PdfSource
    arabic: Uint8Array
}) {
    return (
        <PdfViewer
            source={source}
            formFonts={[arabic]}
            className="h-full w-full"
        />
    )
}
```

Arabic letters join, marks stand at their place, and text from right to left starts at the right edge of the field. Lines break at the width of the shaped text. `openPdf()` has the same option: `pdf.getPdfBlob({ formValues, formFonts })`.

- **Fonts in the PDF** are enough for these scripts if the whole font is embedded. Most files embed only the glyphs they show, which cannot set new text.
- **A character without a font** rejects with `INCOMPLETE_RENDER` instead of leaving a gap in the file.
- **Download size:** the file embeds only the glyphs it uses. The browser loads the text engine of the viewer, about 3 MB, when a value or a WOFF2 or WOFF file in `formFonts` needs it for the first time.

#### Control the viewer from your app

Your app can set the current page, the zoom and the search, and follow what the reader does. The toolbar of the viewer and your own controls then always show the same values:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-control.tsx#viewer-control -->

```tsx
import PdfViewer, { type PdfSource } from '@rentnerkev/pdf/viewer'
import { useState } from 'react'

export function ContractReader({ source }: { source: PdfSource }) {
    const [page, setPage] = useState(1)
    const [scale, setScale] = useState(1)
    const [searchQuery, setSearchQuery] = useState('')
    return (
        <section className="flex h-full flex-col">
            <nav className="flex gap-2" aria-label="Contract">
                <button type="button" onClick={() => setPage(1)}>
                    Summary
                </button>
                <button type="button" onClick={() => setPage(4)}>
                    Signatures
                </button>
                <button type="button" onClick={() => setScale(1)}>
                    Actual size
                </button>
                <button
                    type="button"
                    onClick={() => setSearchQuery('notice period')}
                >
                    Notice periods
                </button>
                <output>
                    Page {page} at {Math.round(scale * 100)} %
                </output>
            </nav>
            <PdfViewer
                source={source}
                page={page}
                onPageChange={setPage}
                scale={scale}
                onScaleChange={setScale}
                searchQuery={searchQuery}
                onSearchQueryChange={setSearchQuery}
                className="min-h-0 flex-1"
            />
        </section>
    )
}
```

| Props                                | Value                                                                       |
| ------------------------------------ | --------------------------------------------------------------------------- |
| `page`, `onPageChange`               | The page at the top of the viewport, counted from 1                         |
| `scale`, `onScaleChange`             | The zoom as a factor from 0.25 to 4, so `1` is 100 %, as for `initialScale` |
| `searchQuery`, `onSearchQueryChange` | The text to find; an empty string ends the search                           |

- All of them are optional and independent. Without `page`, `scale` or `searchQuery`, the viewer keeps the value itself, and the callback still reports every change.
- A callback reports what the reader does, with the toolbar, the keyboard, a link, the outline or by scrolling. It does not repeat a value that comes from your app.
- With `scale` or `searchQuery`, the viewer waits for the new value from your app. Scrolling cannot wait, so `page` moves the viewer only when its value changes.
- A page or zoom out of bounds becomes the nearest possible one, and the callback reports it. A new document opens at `page`; without it, at the page that a PDF [asks for](#how-the-pdf-opens), or at its first one.
- `searchQuery` also works with `toolbar={false}` or `search: false`, for an app with its own search field. Closing the search bar reports an empty string.

#### Language of the viewer

The viewer speaks English. `language={viewerGerman}` switches every text, tooltip, accessible name and message to German:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-language.tsx#viewer-german -->

```tsx
import PdfViewer, { viewerGerman, type PdfSource } from '@rentnerkev/pdf/viewer'

export function DocumentViewer({
    source,
    locale,
}: {
    source: PdfSource
    locale: 'en' | 'de'
}) {
    return (
        <PdfViewer
            source={source}
            language={locale === 'de' ? viewerGerman : undefined}
            className="h-full w-full"
        />
    )
}
```

- `viewerGerman` also formats the amounts, quantities, rates and dates of the [invoice data](#invoice-data) as `1.234,56 €` and `24.12.2026`, and names codes, countries and currencies in German.
- The texts come as an object that your app imports, so an app in English does not load them. The page that the server renders has them from the start.
- The language can change at any time. The viewer keeps the open document, its page and what the reader entered.
- `<PdfViewerProvider language={…}>` sets the language of all viewers in it; `language={{ locale: 'en' }}` makes one of them English again. The [live preview](#live-preview) takes the same `language`. Its variant for [PDF files in the page](#pdf-files-in-the-page) has none.

Every text has a typed key, so you can replace single ones or add a language:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-language.tsx#viewer-texts -->

```tsx
import type { PdfViewerLanguage } from '@rentnerkev/pdf/viewer'

/** German, with a text and the name of a unit of your own. */
export const ownGerman: PdfViewerLanguage = {
    ...viewerGerman,
    downloadButton: 'Als PDF speichern',
    units: { ...viewerGerman.units, HUR: 'Std.' },
}

/** English, with one text of your own. */
export const ownEnglish: PdfViewerLanguage = { title: 'Contract' }

/** A language of your own. Its other texts stay English. */
export const french: PdfViewerLanguage = {
    locale: 'fr',
    nextPageButton: 'Page suivante',
    // The count is 0 while the PDF opens.
    pageCount: (count) => `sur ${count || '–'}`,
    units: { HUR: { one: 'heure', other: 'heures' } },
}
```

- A text that is missing appears in English, also after an update that adds new ones. For a type error instead, annotate your object with `Required<PdfViewerLanguage>`.
- `locale` is a BCP 47 language tag. It formats numbers and dates, and the viewer sets it as its `lang`. Use `{ ...viewerGerman, locale: 'de-CH' }` for Swiss formats. Without a `locale`, the object only replaces texts of the language around it: that of the provider, or English. With a `locale` that is no valid tag, numbers and dates are English and the viewer has no `lang`.
- `units`, `documentTypes`, `taxCategories`, `paymentMeansTypes`, `syntaxes` and `uncheckedParts` hold names by code. Without a `locale`, the object replaces single names as well, as in `language={{ units: { HUR: 'Std.' } }}`. A copy of `viewerGerman` has to copy the table too, as above, or its other names are English.
- A unit has one name for every number, or one for each plural form of the language: `{ one: 'Stunde', other: 'Stunden' }`. The forms are those of `Intl.PluralRules`.
- Keep the object outside of your component or in `useMemo()`: with a new object, the viewer renders all of its texts again.
- In a React server component, `viewerGerman` can only be passed on. Build an object of your own from it in a client component.
- Errors in `onError`, the [findings of the validation](#validate-invoice-xml) and the validation report stay English in every language.

#### Icons and selects of the toolbar

`classNames` adds classes to the parts of the viewer, and `toolbarIcons` replaces the content of its buttons, also with components such as those of `lucide-react`:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-toolbar.tsx#viewer-toolbar -->

```tsx
import PdfViewer, {
    type PdfSource,
    type PdfViewerClassNames,
    type PdfViewerToolbarIcons,
} from '@rentnerkev/pdf/viewer'

const classNames = {
    select: 'rounded-full',
    selectMenu: 'rounded-xl bg-white p-2 text-slate-900 shadow-xl',
    selectOption:
        'rounded-lg px-3 data-active:bg-teal-50 aria-selected:text-teal-700',
} satisfies PdfViewerClassNames

const toolbarIcons = {
    printButton: <img src="/icons/print.svg" alt="" width={16} height={16} />,
} satisfies PdfViewerToolbarIcons

export function StyledViewer({ source }: { source: PdfSource }) {
    return (
        <PdfViewer
            source={source}
            classNames={classNames}
            toolbarIcons={toolbarIcons}
        />
    )
}
```

The selects for the page layout and the theme have these parts:

| Part                            | Element                                                                                                            |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `select`                        | The button of both selects, with `aria-expanded="true"` while its menu is open                                     |
| `pageModeSelect`, `themeSelect` | The button of one of them                                                                                          |
| `selectMenu`                    | The open menu                                                                                                      |
| `selectOption`                  | An option, with `aria-selected="true"` on the current one and `data-active` on the one under the mouse or the keys |

With `unstyled`, the menu has only the look of the browser, so give `data-active` a style of its own: it is what shows where the keyboard is. `toolbarSelect` replaces the selects with a component of your app.

#### Highlights and comments

The **Comments** tab of the sidebar adds highlights and comments to the pages. The printed and downloaded PDF contains them as annotations that other PDF programs show and edit, too. An export of selected pages takes those of its pages along.

- **Highlight** marks the selected text, over several lines and pages if needed. Without a selection, it marks the current match of the search.
- **Comment** places a comment next to the selected text. Without a selection, the next click on a page sets its place. The list then takes the text, which is always plain text.
- The list shows everything in the order of the pages. It leads to the place, changes the text of a comment and removes highlights and comments.

| Key                             | Action                                                                       |
| ------------------------------- | ---------------------------------------------------------------------------- |
| `H`                             | Highlight the selected text or the current match                             |
| `C`                             | Comment on the selected text or match, or at the top of the page without one |
| `←`, `→`, `↑`, `↓` on a comment | Move it, in larger steps with Shift                                          |
| `Enter` on a comment            | Go to its text                                                               |
| `Delete` on a comment           | Remove it                                                                    |
| `Esc`                           | Stop placing a comment                                                       |

Comments that the PDF already contains appear as a tooltip at their place. The viewer does not change or remove them.

`sidebar="comments"` opens the viewer with this tab. It follows the `download` option of `toolbar`, and `annotations` in the same options sets it separately. `onAnnotationsChange` reports all highlights and comments after every change. Another document starts without any.

Without the interface, pass the annotations to `getPdfBlob()` of an opened PDF. All lengths are in points from the top left corner of the page, as `getPageContent()` returns them:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-annotations.ts#annotations -->

```ts
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** Marks the lines of the first page that contain a term and says why. */
export async function markTerm(file: File, term: string): Promise<Blob> {
    const pdf = await openPdf(file)
    try {
        const { text } = await pdf.getPageContent(0)
        const lines = text.filter((line) => line.text.includes(term))
        const [first] = lines
        if (!first) return await pdf.getPdfBlob()
        return await pdf.getPdfBlob({
            annotations: [
                { type: 'highlight', pageIndex: 0, boxes: lines },
                {
                    type: 'comment',
                    pageIndex: 0,
                    x: Math.max(0, first.x - 22),
                    y: first.y,
                    text: `Please check "${term}".`,
                },
            ],
        })
    } finally {
        pdf.close()
    }
}
```

- The viewer does not annotate encrypted PDFs, and the [live preview](#live-preview) has no such tab.
- The annotations are not added to the structure tree of a tagged PDF. A file that conforms to PDF/UA or PDF/A can lose its conformance.
- Annotations change a signed PDF after its signature, and a check of the signature reports that.

#### Export pages from the viewer

The **Export** tab of the sidebar downloads selected pages as a new PDF. Its list shows the pages in the order of the new file. A click selects a page, and a click with Shift selects every page up to it. The buttons above the list move the selected pages and turn them. Without a selection, the export takes all pages. Values filled into a form are part of it, and the rules of [`exportPages()`](#export-pages-of-a-pdf) apply.

The whole tab works with the keyboard. In the list:

| Key                         | Action                                           |
| --------------------------- | ------------------------------------------------ |
| `↑`, `↓`, `Home`, `End`     | Go to another page; with Shift, select the range |
| Space                       | Select the page or remove it from the selection  |
| `Shift` + Space             | Select the range up to the page                  |
| `Ctrl` + `A` or `⌘` + `A`   | Select all pages, or none if all are selected    |
| `Alt` + `↑` and `Alt` + `↓` | Move the selected pages                          |
| `R`                         | Turn the selected pages clockwise by 90 degrees  |
| `Enter` or a double click   | Show the page in the viewer                      |

**Add PDFs** merges other files with the open document. A list then shows all files in the order of the new PDF, and its buttons move or remove them. Page selections apply to the open document, and the added files keep all of their pages. The rules are those of [`mergePdfs()`](#merge-pdfs). If a file is damaged or encrypted, the tab names it. The files stay on the device, and all files together can have up to 128 MiB.

`sidebar="export"` opens the viewer with this tab. `toolbar={{ download: false }}` hides it together with the download button, and `exportPages` in the same options sets it separately. The viewer does not export pages of encrypted PDFs, and the [live preview](#live-preview) has no such tab.

Without the interface, pass the selection to `getPdfBlob()` of an opened PDF. `before` and `after` take other PDFs as bytes or Blobs, or as `{ pdf, pages }` with a selection of their own:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-export.ts#export -->

```ts
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** The first page of a PDF, its third one turned to the right, then the terms. */
export async function exportSelection(file: File, terms: Blob): Promise<Blob> {
    const pdf = await openPdf(file)
    try {
        return await pdf.getPdfBlob({
            pages: [0, { pageIndex: 2, rotate: 90 }],
            after: [terms],
        })
    } finally {
        pdf.close()
    }
}
```

The first export loads the WebAssembly engine in the worker of the viewer, as the download of a `document` source does.

#### Invoice data

The **Invoice** tab of the sidebar shows the whole electronic invoice beside its pages: the document header, the parties (seller, buyer, payee and tax representative), delivery, references, line items, allowances and charges, the VAT breakdown, totals, payment instructions and notes. It leaves out what the invoice does not contain. **Download XML** saves the embedded file byte for byte. Everything happens in the browser, and nothing is sent to a server.

The tab is off by default. `toolbar={{ invoice: true }}` adds it, and `sidebar="invoice"` also opens the viewer with it.

| The PDF holds                                                          | In the tab                                                   |
| ---------------------------------------------------------------------- | ------------------------------------------------------------ |
| An invoice that the [support table](#e-invoice-support) lists as read  | Shown; an unknown profile with its identifier                |
| ZUGFeRD 1.0, Order-X, and other XML under one of the file names        | Reported as another kind of data, with the XML to save       |
| Damaged XML or XML with a document type declaration                    | Reported as damaged, with the XML to save                    |
| XML in an encoding that the reader does not support, such as Shift_JIS | Reported with the name of the encoding, with the XML to save |
| None                                                                   | Reported                                                     |

- The viewer finds the invoice file [by its name](#e-invoice-support), as `getInvoiceFile()` does.
- The tab formats amounts, each in its own currency, quantities, rates and dates in the [language of the viewer](#language-of-the-viewer), English by default. It names codes beside their value, such as "Credit note (381)", "4 pieces (H87)", "SEPA credit transfer (58)", "Standard rate (S)" or "Germany (DE)": document types, common UN/ECE Recommendation 20 units, payment means, VAT categories, countries and currencies. A code it does not know stays as it is.
- Each formatted value has the text of the XML as its tooltip. **Show original values** shows every value as the XML has it.
- Line items, allowances and charges, the VAT breakdown and the totals are tables. The item name of a line with more data, such as a description, identifiers or allowances, is a button that opens it below the line.
- The sidebar is wider while the tab is open. In a viewer that is narrower than about 560 pixels, such as on a phone, the tab covers the pages. A **Page** button of the comparison, the page controls and the search show the page in its place, and the sidebar button brings the tab back where it was.
- A table that is wider than the tab scrolls sideways on its own, also with the keyboard.
- Supporting documents appear with their references, file names and types. A **Download** button with the file name saves a file that the XML embeds, such as a time sheet. An external address stays a text: the viewer neither links nor loads it.
- The tab reads and validates the XML with the WebAssembly module of the reader on the page. Where the page cannot instantiate it, for example under a Content Security Policy without `'wasm-unsafe-eval'` in `script-src`, the viewer's worker reads and validates the XML instead, as it compiles the PDF engine for such a page. The XML stays in the browser either way.
- The [live preview](#live-preview) has no such tab.
- An [invoice XML file](#invoice-xml-files) as the source shows the same view in place of the pages.

**Embedded files** are as untrusted as the invoice. The tab decodes a file only when the reader saves it, and never opens or previews it:

- The button shows the name that the file is saved under. It is the name in the XML with `_` for path separators, control characters and others that a file system rejects, and without bidirectional characters, which could disguise its extension. It avoids the names that Windows reserves and has at most 200 bytes. A file without a name gets the reference of its document. Browsers may replace further characters and rename shortcuts, such as `.lnk` files.
- The file keeps the MIME types that EN 16931 allows: PDF, PNG, JPEG, CSV, XLSX and ODS. With one of them, a name that does not end in the extension of its type gets it, so `timesheet` with the type `application/pdf` becomes `timesheet.pdf`. A file of any other type keeps its name and is saved as `application/octet-stream`. The viewer does not check whether the content fits the type, or scan it for malware.
- Content that is not valid Base64, or that lacks its padding, is not saved. The tab says that the file is damaged, and the error goes to `onError`.
- `toolbar={{ download: false }}` does not hide these buttons. It removes the download of the PDF; the tab, which has its own option, keeps **Download XML**, and that file holds the embedded files as well. The part `downloadInvoiceAttachmentButton` of `classNames` styles or hides them.

**Comparison with the pages** comes first in the tab. It looks for the main values of the invoice data in the text of the pages: the invoice number, the issue and due dates, the names and VAT identifiers of the parties, the IBANs, the totals, and the rate, taxable amount and VAT amount of each VAT breakdown. Allowances, charges, prepaid and rounding amounts count when they are not zero; a VAT rate of zero does not, because pages name the exemption instead. Each value is **Matches**, **Differs**, **Not found** or **Not comparable**, values that differ first. A **Page** button beside a value goes to where the pages show it, and the pages highlight what the comparison found while the tab is open. The highlights are not in the list of marks and not in a saved PDF.

The comparison is a heuristic. It reads the text of the pages, so it can miss a value, for example in an unusual layout, or take one from the wrong place. It does not replace the validation of the invoice. Its rules:

- Amounts, rates and dates count in German and English formats: `1.234,50`, `1,234.50`, `1234,50`, `19 %`, `7,5%`, `01.12.2026`, `1.12.26`, `2026-12-01`, `1. Dezember 2026`, `1 December 2026` and `Dec 1, 2026`. An amount needs exactly two decimals; its sign and currency are not compared. A date with slashes, such as `01/12/2026`, reads as day first or month first only where another slash date of the document can only be read one way, such as `25/12/2026`.
- A value must stand on its own: `42` is not found in `RE-42`, and `Muster GmbH` not in `Muster GmbH & Co. KG`. IBANs and VAT identifiers may be written in groups. Invoice numbers and names with fewer than four letters or digits are compared only beside a label.
- A German or English label, such as `Rechnungsnummer`, `Fällig am`, `USt-IdNr.` or `Amount due`, names the value after it on the same line. A short or common label, such as `Total` or `Datum`, counts only at the start of its line or cell, with no other words in that cell.
- A value differs when a label for it shows another value. Where a label can name several values, such as `Gesamt` for the total with VAT and the amount due, another value under it counts only if the value itself is found nowhere.
- A value is not comparable when no page has text, as on a scan, when the same label shows it and another value, when the pages write it only ambiguously, or when it is not found but a page has no text. Nothing counts as a match on a partial or ambiguous hit.

**Validation** follows. Once the tab has read the invoice, it checks the XML with [`validateXmlInvoice()`](#validate-invoice-xml), with the same copy of the reader, and shows the result:

| Result                              | The tab shows                                                                   |
| ----------------------------------- | ------------------------------------------------------------------------------- |
| No errors or warnings               | **Valid: no errors or warnings.**                                               |
| Warnings only                       | **Valid with 2 warnings.**                                                      |
| Errors                              | **Invalid: 3 errors, 1 warning.**                                               |
| Factur-X MINIMUM or BASIC WL        | **Not validatable.** with the reason: these profiles do not conform to EN 16931 |
| XML that the validation cannot read | **The validation could not read the XML.**                                      |

- Below the verdict, the tab names the profile, the syntax and the rules: EN 16931, and for XRechnung also XRechnung 3.0.2. **Not checked** lists what the validation leaves out, such as elements the rules do not use and, for EXTENDED, the parts beyond EN 16931.
- The findings follow in a list for each severity, errors first. Each list opens and closes with its summary, and only the first is open at first. A finding names its rule, the business terms it concerns (`BT-…` and `BG-…`), its message, and its line, column and path in the XML. A button for each section of the tab that shows those terms, such as **Parties**, moves the focus to that section.
- At most 1,000 findings are listed; the tab says when there are more.
- **Download report** saves the result as the JSON [validation report](#validation-report), named after the PDF, or for an [XML source](#invoice-xml-files) after the XML file, such as `RE-2026-0042-validation.json`. The report names the XML file as the PDF embeds it and holds its SHA-256 hash. Errors while saving go to `onError`.
- The validation is a technical check of the XML against these rules, not a legal or tax assessment of the invoice, and the tab says so.
- The section, its findings and the report builder load on demand with the first result. Another source or unmounting the viewer stops a validation without an error. Errors of the validation go to `onError`, and the tab says it could not validate the invoice.

Without the interface, `getInvoiceFile()` of an opened PDF returns the name and the original XML:

<!-- snippet: web/src/tests/docs/usage/preview/viewer-invoice.ts#invoice -->

```ts
import { openPdf } from '@rentnerkev/pdf/viewer/core'

/** The XML of an electronic invoice, or undefined for any other PDF. */
export async function readInvoiceXml(file: File): Promise<string | undefined> {
    const pdf = await openPdf(file)
    try {
        const invoice = await pdf.getInvoiceFile()
        return await invoice?.xml.text()
    } finally {
        pdf.close()
    }
}
```

[`openInvoice(file)`](#received-invoices) reads the data of the invoice as well, on a page and on a server.

#### Invoice XML files

`PdfViewer` also takes the XML of an electronic invoice as its `source`, such as an XRechnung file that arrives without a PDF. It tells XML from a PDF by the first KiB of the file, not by its name or MIME type: XML starts with markup, declares itself as XML or names a namespace, and holds no `%PDF-` header. A file named `invoice.pdf` that holds XML is shown as XML, and an HTML page, such as the error page of a server, still fails as a PDF.

The viewer shows the invoice in place of the pages, as the [Invoice tab](#invoice-data) does and without `toolbar={{ invoice: true }}`, with its validation first. XML that holds no invoice the viewer can show, damaged XML and unsupported encodings get the same states as in the tab. **Download XML** saves the file byte for byte, named after `fileName` with `.xml`, the `File` or the URL, or else `document.xml`.

Once the viewer shows the invoice, **Download PDF** beside it saves the PDF that [`renderXmlInvoice()`](recipes/zugferd.md#invoices-as-xml) renders for the file, in German if the [language of the viewer](#language-of-the-viewer) is German and otherwise in English, under the name of the XML file with `.pdf`, such as `RE-2026-0042.pdf` or `document.pdf`. The PDF is a view of the XML: it names the XML file and its SHA-256 hash as the original invoice and embeds no XML, so `getInvoiceFile()` finds nothing in it. While the PDF is written, the button is disabled; another source or unmounting the viewer stops it, and errors go to `onError`.

For such a source, the browser loads only the WebAssembly module of the reader, `rentnerpdf_invoice.wasm`: not the PDF engine, its WebAssembly modules or the viewer's worker. For a URL whose path ends in `.pdf`, `PdfViewer` starts the PDF engine while the request is pending, as `openPdf()` does, and stops it again if the file is XML. For any other URL that does not end in `.xml`, the page loads the engine and the script of the worker during the first render, so a PDF does not wait for its server, and stops both if the file is XML. Under a Content Security Policy without `'wasm-unsafe-eval'` in `script-src`, the viewer starts its worker only to read the XML, and another to validate it: each loads the reader without the PDF engine and ends after its work.

**Download PDF** loads the rest on its first click: a script that lays out the invoice on the page, and the viewer's worker, which writes the PDF with the PDF engine and Noto Sans and ends with it. The page itself never loads the PDF engine, so the button works under such a policy too, and the [Vite plugin](recipes/tanstack-start.md#configuration) needs no `client: 'allow'` for it.

| Props for an XML source                                                                                                                                                                                             | Effect                                                                                                            |
| ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------- |
| `source`, `assetBaseUrl`, `rangeRequests`, `onProgress`, `onError`                                                                                                                                                  | As for a PDF; an XML file that the first range does not hold is downloaded whole                                  |
| `fileName`                                                                                                                                                                                                          | The name for **Download XML** and, with `.pdf`, for **Download PDF**                                              |
| `toolbar`                                                                                                                                                                                                           | Only `fullscreen` and `theme`; the controls for pages, search, files and the sidebar and their shortcuts are gone |
| `title`, `toolbarIcons`, `toolbarSelect`, `tooltip`, `nonce`, `className`, `style`, `classNames`, `theme`, `unstyled`, `language`                                                                                   | As for a PDF; `classNames.invoiceSource` styles the container of the invoice                                      |
| `initialScale`, `page`, `onPageChange`, `scale`, `onScaleChange`, `searchQuery`, `onSearchQueryChange`, `sidebar`, `initialPageMode`, `initialView`, `password`, `formFonts`, `onFormChange`, `onAnnotationsChange` | None; they apply to the next PDF source                                                                           |

### PDF files in the page

`<PdfDownload>` renders a document in the browser and downloads the PDF. It takes the [same component](#live-preview) as the preview:

<!-- snippet: web/src/tests/docs/usage/preview/download.tsx#download -->

```tsx
import { PdfDownload } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

export function InvoiceDownload({ draft }: { draft: Draft }) {
    return (
        <PdfDownload
            document={<Invoice {...draft} />}
            fileName={`invoice-${draft.number}.pdf`}
            fallback="Rendering …"
            error={(error) => <p role="alert">{String(error)}</p>}
        >
            Download
        </PdfDownload>
    )
}
```

Nothing renders before the click, so a page with the button loads neither the engine nor the fonts until then. When your server renders the PDF, it needs no component: `<a href="/api/invoices/42" download>` with a route that answers with [`pdfResponse()`](#pdf-responses) is enough. `<PdfDownload>` is for documents that should not go through a server, such as a draft that is not saved yet.

`usePdf()` keeps the PDF of a document while it changes, for an interface of your own, for example with the page count or the [progress](#progress):

<!-- snippet: web/src/tests/docs/usage/preview/pdf-link.tsx#link -->

```tsx
import { usePdf } from '@rentnerkev/pdf/react'
import { type Draft, Invoice } from './invoice.tsx'

// Renders as soon as the page shows it, because the text needs the PDF.
export function InvoiceLink({ draft }: { draft: Draft }) {
    const { state } = usePdf(<Invoice {...draft} />)
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    return (
        <a href={state.url} download={`invoice-${draft.number}.pdf`}>
            Invoice ({state.pageCount} pages)
        </a>
    )
}
```

For the PDF in the browser's own viewer, show `state.url` in an `<iframe>`. That viewer has its own toolbar, looks different in every browser and starts at the first page after each change:

<!-- snippet: web/src/tests/docs/usage/preview/pdf-link.tsx#frame -->

```tsx
/** The PDF in the viewer of the browser. */
export function InvoiceFrame({ draft }: { draft: Draft }) {
    const { state } = usePdf(<Invoice {...draft} />)
    if (state.status === 'failed') return <p>{String(state.error)}</p>
    if (state.url === undefined) return <p>Rendering …</p>
    // A key per file keeps the history of the page empty.
    return <iframe key={state.url} src={state.url} title="Invoice" />
}
```

`<PdfPreview document>`, `<PdfDownload>` and `usePdf()` take documents of React components, of the own JSX runtime and of the factories. The first one that renders starts the engine in its Web Worker, and all of them on a page share it. For React components, the browser also loads React's renderer with the first of them, about 60 KB compressed.

#### Own fonts in the browser

Import the file with [`configurePdf()`](#one-setup-for-all-renders) in your page, too. Your theme and limits apply there as they are. The page cannot read `fonts/Brand.ttf` from the disk of your server, so `browser` names the fonts that it loads, for example from the `public` folder:

<!-- snippet: web/src/tests/docs/usage/preview/pdf.config.ts#config -->

```ts
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({
    fonts: ['fonts/Brand.ttf'],
    theme: { '--color-brand': '#0f766e' },
    browser: { fonts: ['/fonts/Brand.woff2'] },
})
```

`browser` takes the same options, except `backend` and `threads`, and they replace the others in the browser. If `fonts` has a path and `browser` names no fonts, a render in the browser fails and says so; `browser: { fonts: [] }` renders with the bundled Noto Sans. The server ignores `browser`.

If you need several engines, create them yourself and pass one as `engine`: `usePdf(document, { engine: pdfEngine })`, `<PdfPreview document={…} engine={pdfEngine} />` or `<PdfDownload document={…} engine={pdfEngine}>`. The variable keeps one engine for the page, because the function is called for every render:

<!-- snippet: web/src/tests/docs/usage/preview/worker-engine.ts#engine -->

```ts
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'

// One engine per page, started by the first render.
let engine: Promise<WorkerEngine> | undefined
export function pdfEngine(): Promise<WorkerEngine> {
    return (engine ??= createWorkerEngine({
        theme: { '--color-brand': '#0f766e' },
    }))
}
```

- `createWorkerEngine(options)` takes the engine options of `createEngine()` except `backend` and `threads` (`fonts`, `theme`, `limits`, `strict`, caches, `wasmModule`) and returns an engine with `render()`, `renderDetailed()` and `renderPreview()`: the same bytes, warnings and errors (codes, IR paths, JSX sources) as `createEngine({ backend: 'wasm' })`. It starts the worker of the package, or takes [your own](#your-own-worker) as `worker`. It works in browsers only; on a server, use `render()` or `createEngine()`.
- Components are evaluated on the page. The encoder transfers the buffers it creates to the worker, and the worker transfers the PDF buffer back. Caller-owned buffers are copied once the components are evaluated (fonts when `registerFont()` is called), so they stay usable on the page and later changes do not reach a render that waits for the worker. One render at a time runs in the worker, in call order. An aborted `signal` rejects at once and a waiting render never reaches the worker; a render already in the worker finishes there and its result is dropped. `registerFont()` and `close()` work as on [`createEngine()`](#fonts-later-and-closing); `close()` also stops the worker.
- `usePdf(document, { engine, debounceMs, onError })` renders when the document content changes and settles for `debounceMs` (200 by default). A function, a `Map` or an object of a class in the props compares by its identity. Define it outside of your component or with `useCallback()` or `useMemo()`: the hook renders your component with every step of the PDF, so a new one each time never settles, and the hook throws an error that says so. A newer document aborts the render in progress. `state` holds `status` (`idle`, `rendering`, `done`, `failed`), the latest `pdf`, its object `url`, `pageCount`, `warnings`, `diagnostics` and `error`, and while a render runs its [`progress`](#progress). The previous PDF stays visible while a newer one renders or fails. `onError` is called with the error of each failed render, not of an aborted one. The hook revokes its object URL when the PDF is replaced and on unmount. Without `engine`, the document renders with the engine that the page shares, which starts with the first render and never on a server. If it cannot start or its worker fails, the next render starts another one. As `engine`, pass an object with `renderDetailed()`, a promise of one, or a factory. The hook calls the latest factory when a render starts. Changing the renderer object or promise starts a new render.
- `<PdfPreview document>` takes an object with `renderPreview()` as `engine`, a promise of one, or a factory, as `usePdf()` does with `renderDetailed()`. For a document of React components, all three need an engine of `createWorkerEngine()` or `createEngine()`, not an object of your own around it.
- `<PdfDownload>` is a `<button type="button">` and passes other props, such as `className`, `disabled` and `onClick`, to it. A click renders the current `document` and saves it as `fileName`; `onClick` runs first, and `event.preventDefault()` keeps the download from starting. While the PDF renders, the button shows `fallback` instead of its content, has `aria-busy` and `aria-disabled` and ignores further clicks; for a style, use the class `aria-busy:opacity-50`. `error` is a node or a function of the error and appears after the button when the render fails, until the next click tries again; without it, the error goes to the console. A missing document disables the button, and leaving the page cancels the render.
- The worker engine needs neither cross-origin isolation (`Cross-Origin-Opener-Policy` and `Cross-Origin-Embedder-Policy` headers) nor `SharedArrayBuffer`; the browser check in CI runs without them. It needs module workers (`{ type: 'module' }`). A Content Security Policy of the page has to allow the worker (`worker-src 'self'`); one that the server sends with the worker's script has to allow WebAssembly (`script-src 'wasm-unsafe-eval'`). A worker that fails to load, or whose module throws at the top, rejects `createWorkerEngine()` and every waiting render. If a file of the engine cannot load, the error names it.

#### Your own worker

An app that needs its own code in the worker, or a worker script from its own origin while the other files come from a CDN, writes the worker module itself:

<!-- snippet: web/src/tests/docs/usage/preview/pdf.worker.ts -->

```ts
// pdf.worker.ts runs in the Web Worker and renders with WebAssembly.
import { serveRenderWorker } from '@rentnerkev/pdf'

serveRenderWorker()
```

Pass it to the engine in exactly this form, which bundlers recognize:

<!-- snippet: web/src/tests/docs/usage/preview/worker-engine.ts#worker -->

```ts
export function engineInOwnWorker(): Promise<WorkerEngine> {
    return createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
    })
}
```

`worker` also takes a `MessagePort` whose other end is served with `serveRenderWorker(port)`. The engine owns the worker: `close()` stops it.

### Browser assets

Rendering in a browser needs the WebAssembly engine and, unless `defaultFont: false`, the bundled fonts:

| What renders                                                                                                  | Script                 | Engine                                              |
| ------------------------------------------------------------------------------------------------------------- | ---------------------- | --------------------------------------------------- |
| The package's worker: `usePdf()`, `<PdfPreview>`, `<PdfDownload>` and `createWorkerEngine()` without `worker` | `rentnerpdf_worker.js` | `rentnerpdf_browser.wasm`, about 1.3 MB with Brotli |
| [Your own worker](#your-own-worker) and `createEngine({ backend: 'wasm' })`                                   | `rentnerpdf_wasm.js`   | `rentnerpdf_wasm_bg.wasm`, about 2 MB with Brotli   |

Both write the same PDF. The smaller engine leaves out the word dictionaries for the line breaks of Thai, Lao, Khmer and Myanmar. The worker loads the one that a document needs, 0.1 to 0.3 MB, before it renders such a text for the first time (`rentnerpdf_dictionary_thai.bin` and so on). Let your server compress `.wasm` files: without compression, the smaller engine has 4.3 MB.

- **Vite**, also with TanStack Start: add the [plugin](recipes/tanstack-start.md#configuration) to `vite.config.ts`. Rendering in the browser needs nothing else.

    ```ts
    import { rentnerPdf } from '@rentnerkev/pdf/vite'
    import { defineConfig } from 'vite'

    export default defineConfig({ plugins: [rentnerPdf()] })
    ```

- **Next.js** with Turbopack serves the files with the app, without a plugin ([recipe](recipes/nextjs.md#pages-from-the-browser)).
- **Other bundlers:** [copy the files](#copy-the-engine-files).

The Vite plugin serves the files of the installed version in `vite dev` and adds them to the client build, with any `base`. There is nothing to turn on: a build gets the files when the code of a page or a worker can load them after tree shaking, for example with `usePdf()`, `<PdfPreview>` or `createWorkerEngine()`. Pages that call `readXmlInvoice()`, `validateXmlInvoice()` or `createInvoice()` get only `rentnerpdf_invoice.wasm`. An app that renders only on the server ships no more files, and the browser downloads a file only when it needs it: a live preview with pages from a route never loads the engine. A worker imported with `?worker&inline` has no URL of its own that the files could be next to, so it still needs copies.

`rentnerPdf()` is a stable API: its name, the option `client` with `'error'` (the default) and `'allow'`, and what it does. It keeps the package external and complete in Nitro builds, rejects engine code in client bundles, serves the engine files, and refreshes open pages in `vite dev`. When Vite or Nitro change, a new version of RentnerPDF adapts the plugin, and your configuration stays as it is. Not part of the promise are the hooks of the returned object, the wording of messages, the names of the emitted files, and that a released version works with every later version of Vite or Nitro: [Compatibility](#compatibility) names the tested versions.

Server bundles keep `@rentnerkev/pdf` external to preserve its access to the optional addon, WebAssembly and fonts. Nitro does this through the [Vite plugin](recipes/tanstack-start.md#configuration) (`traceDeps`) and Next.js through `serverExternalPackages` ([recipe](recipes/nextjs.md)). An esbuild Node ESM bundle can use `--external:@rentnerkev/pdf` and load the installed packages at runtime.

Not in this release:

- **Interrupting a running render** inside the worker (it needs `SharedArrayBuffer` and cross-origin isolation).
- **Rendering on the page by default** in TanStack Start and other Nitro apps: the Vite plugin fails client builds that keep `createEngine()`, `render()` or `renderToPdf()` after tree shaking, and `rentnerPdf({ client: 'allow' })` permits them. Components, factories, `usePdf()`, `<PdfPreview>`, `PdfViewer` and `createWorkerEngine()` need no option ([recipe](recipes/tanstack-start.md#configuration)).

#### Copy the engine files

Where the bundler does not serve the files:

1. Copy `dist/wasm/pkg/` and `dist/fonts/` of the installed `@rentnerkev/pdf` into the app's static files and keep both folder names, for example to `public/rentnerpdf/wasm/pkg/` and `public/rentnerpdf/fonts/`. Copy them in a build step, so they always match the installed version and new files come along, such as `rentnerpdf_browser.wasm` and the dictionaries since 1.5.1. Files from a version before 1.2.0 are refused with an error that names their version.
2. Pass the directory to the engine: `createWorkerEngine({ assetBaseUrl: '/rentnerpdf/' })`, which `usePdf()` and `<PdfPreview>` then take as `engine`, or `createEngine({ backend: 'wasm', assetBaseUrl: '/rentnerpdf/' })`. A relative URL resolves against the page. The worker comes from there too, and browsers start workers only from the origin of the page: for a directory on another origin, such as a CDN, pass [your own worker](#your-own-worker). A query on the URL, such as the token of a signed CDN URL, is added to every file the engine loads from there.

A Vite app that copied the files before the plugin served them can remove its copies and `assetBaseUrl`; otherwise its build holds the files twice. Keep both for workers imported with `?worker&inline`.

`wasmModule` takes the `.wasm` file from elsewhere, for example from `@rentnerkev/pdf/wasm-binary` as an asset URL (`import wasmUrl from '@rentnerkev/pdf/wasm-binary?url'` in Vite). That is the larger engine with all dictionaries, also for the package's worker. `fonts` with `defaultFont: false` replaces the default fonts; the glue still loads from `wasm/pkg/` under `assetBaseUrl`. The worker engine resolves a relative `wasmModule` URL against the page, like `assetBaseUrl`. Without `assetBaseUrl`, the engine looks next to its bundled code: the glue and the package's worker in `./pkg/` and the fonts in `../fonts/`, relative to the chunk that holds the loader, as the [playground build](../scripts/playground/build.ts) lays them out. Only the first WebAssembly engine of a page or worker loads the engine, with its `assetBaseUrl` and `wasmModule`.

## Errors, warnings and diagnostics

### Errors

Rendering fails with a `RentnerPdfError` for invalid documents and resources; errors your components throw pass through unchanged (with a `componentStack`).

<!-- snippet: web/src/tests/docs/usage/errors.tsx#errors -->

```tsx
import { render, RentnerPdfError } from '@rentnerkev/pdf'

function describeError(error: unknown): string {
    if (!(error instanceof RentnerPdfError)) return String(error)
    // error.code: 'INVALID_DOCUMENT', 'UNSUPPORTED_IMAGE', 'LIMIT_EXCEEDED', …
    // error.path: the IR path, for example 'pages[0].children[0]'
    // error.source: where the element was written (development JSX runtime)
    // error.componentStack: the components that were rendering
    return [`${error.code}: ${error.message}`, error.componentStack]
        .filter(Boolean)
        .join('\n')
}

let report = ''
try {
    // Text belongs inside <Text>, not directly inside a <View>.
    await render(
        <Document>
            <Page>
                <View>Loose text</View>
            </Page>
        </Document>,
    )
} catch (error) {
    report = describeError(error)
}
```

| Code                     | Meaning                                                                                                                                                                         |
| ------------------------ | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `INVALID_DOCUMENT`       | The tree breaks a rule: text outside `Text`, an unknown prop, a duplicate `id`, a bad `href`                                                                                    |
| `FONT_NOT_FOUND`         | Text to draw but no font registered (`defaultFont: false` without `fonts`)                                                                                                      |
| `UNSUPPORTED_FONT`       | Font bytes that cannot be read                                                                                                                                                  |
| `UNSUPPORTED_IMAGE`      | Image, SVG or letterhead bytes that cannot be decoded                                                                                                                           |
| `UNSUPPORTED_CLASS`      | A class or value problem in `strict` mode                                                                                                                                       |
| `LIMIT_EXCEEDED`         | A [limit](#limits) was hit                                                                                                                                                      |
| `INCOMPLETE_RENDER`      | The React render did not complete (an error or pending `<Suspense>` boundary)                                                                                                   |
| `ABORTED`                | A `signal` (or `timeoutMs` of `renderToPdf`) stopped the render, or `close()` cancelled it                                                                                      |
| `ENGINE_CLOSED`          | A method of an engine that [`close()`](#fonts-later-and-closing) released                                                                                                       |
| `INVALID_PAGE_SELECTION` | [`exportPages()`](#export-pages-of-a-pdf) and [`mergePdfs()`](#merge-pdfs): pages the PDF does not have, a page listed twice or an empty list                                   |
| `UNSUPPORTED_PDF`        | [`exportPages()`](#export-pages-of-a-pdf), [`mergePdfs()`](#merge-pdfs) and `getInvoiceFile()`: a damaged PDF, or an encrypted one with `'encrypted'` in `error.details.reason` |
| `STANDARD_VIOLATION`     | The selected [standard](#pdfa-and-attachments) forbids something in the document                                                                                                |
| `UNSUPPORTED_LETTERHEAD` | WebAssembly engine only: a letterhead in a document with a [standard](#pdfa-and-attachments)                                                                                    |
| `INTERNAL`               | A bug in RentnerPDF; please report it                                                                                                                                           |

`error.path` is the IR path of the node (`pages[0].children[2]`), or of the field for an unknown field or a value of the wrong type (`pages[0].children[2].className`). With the development JSX runtime `error.source` names the file and line; on the React path, development builds add the component stack. A [strict mode](#strict-mode) error names the warning it was made from in `error.warning`.

### Setup mistakes

When the first render fails, the cause is often the JSX runtime or a value that is no element. Except for the last one, these messages have the code `INVALID_DOCUMENT`:

| The message contains                                                                         | Cause and fix                                                                                                                                                                                                                                        |
| -------------------------------------------------------------------------------------------- | ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `Expected an element such as <Report /> …, found a React element`                            | Without `jsxImportSource`, JSX makes React elements. Set it to `@rentnerkev/pdf` and import the components from there ([own JSX runtime](#own-jsx-runtime)), or use the components and `renderToPdf()` of `@rentnerkev/pdf/react` ([React](#react)). |
| `Expected an element, a string or a number as a child, found a React element`                | One file of the document, such as that of a component, still makes React elements. Set `jsxImportSource` for it as well.                                                                                                                             |
| `Expected an element such as <Invoice /> …, found function Invoice`                          | The component itself was passed instead of an element: write `render(<Invoice />)` instead of `render(Invoice)`.                                                                                                                                     |
| `Expected an element …, found a promise`                                                     | A function that returns a promise was called. Await it, or write it as an element: components can be `async`.                                                                                                                                        |
| `Expected an element …, found undefined`, `found an instance of Uint8Array` or another value | The engine takes elements and the result of [`document()`](#factories). `undefined` often comes from a function without `return`.                                                                                                                    |
| `<Text> from @rentnerkev/pdf/react renders only with renderToPdf()`                          | The own JSX runtime got a React component. Import the components from `@rentnerkev/pdf`.                                                                                                                                                             |
| `invalid value "A9", expected one of "A0", "A1", …`                                          | A prop has a value that does not exist. The message lists the allowed values, here for the `size` of a [`Page`](#document-and-page).                                                                                                                 |
| `Objects are not valid as a React child`                                                     | An error of React: `renderToPdf()` got an element of the own JSX runtime. Remove `jsxImportSource` for this file and import the components from `@rentnerkev/pdf/react`, or use the components and `render()` of `@rentnerkev/pdf`.                  |

### Warnings

Problems the engine can work around are warnings. `renderDetailed()`, `renderToPdfDetailed()` and `renderMany()` return them. During development, the other methods write them to the console, and [`onWarning`](#warnings-in-the-console-and-onwarning) receives them from every method. A problem that repeats is reported once, at its first node.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#warnings -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine()
const typo = (
    <Document>
        <Page className="p-page">
            <Text className="pading-4 hover:underline">Hello</Text>
        </Page>
    </Document>
)
const { warnings } = await engine.renderDetailed(typo)
// [{ code: 'UNKNOWN_CLASS', className: 'pading-4', suggestion: 'p-4', path, source, … },
//  { code: 'IGNORED_VARIANT', className: 'hover:underline', path, source, … }]
```

Each warning includes a `code`, a `message` and the node's `path`. Class warnings can also include `className` and a `suggestion`; warnings about fonts and properties a `suggestion`. The development JSX runtime can add the `source`. Warning codes include `UNKNOWN_CLASS` (with a `suggestion` if a close match exists), `INVALID_VALUE`, `UNSUPPORTED_CLASS`, `IGNORED_VARIANT`, `NO_EFFECT`, `MISSING_GLYPH`, `UNREGISTERED_FONT` (a `font-family` without a registered font), `UNSUPPORTED_SVG_FEATURE`, `UNKNOWN_PROPERTY`, `UNKNOWN_OPTION` and `DEBUG_LAYOUT` (the pages show [the boxes of the layout](#see-the-boxes-of-the-layout)). `engine.themeWarnings` uses `INVALID_THEME`. Tagged documents also use `UNKNOWN_ROLE` and `MISSING_ALT_TEXT`.

`UNKNOWN_PROPERTY` is a property that a component does not know, for example `language` instead of `lang` in a spread prop or in JavaScript, where the type checker does not see it. The message names the component, and a close match is the `suggestion`. An event handler such as `onClick` gives this warning too, because a PDF has no events. `key`, `ref`, `children`, `data-*` attributes and properties with the value `undefined` do not. A property that repeats, for example in every row of a table, is reported once, at its first element. It works for the components of both runtimes and for the factories.

`UNKNOWN_OPTION` is an option that a function does not know, for example `onProgres` instead of `onProgress`. It has no `path`. A name that is meant to protect the PDF, such as `encrypton` or `userPassword` outside of `encryption`, fails with a `TypeError` instead, because the PDF would be open to everyone. `configurePdf()` refuses every unknown name.

#### Warnings in the console and `onWarning`

If `NODE_ENV` is `development`, as in the development servers of Vite, Next.js and TanStack Start, methods that do not return warnings write each one once per engine to the console, with its path and, if known, its source file and line:

```text
RentnerPDF UNKNOWN_CLASS: `pading-4`: unknown class; did you mean `p-4`? (at pages[0].children[0], src/letter.tsx:12:13)
```

With any other `NODE_ENV`, or without one, nothing is logged, because a warning can contain characters of the document. For a script that you start yourself, set `NODE_ENV=development`.

`onWarning` takes the place of the console, also in production. It is an option of `createEngine()`, `createWorkerEngine()` and every render, and receives the same warnings that `renderDetailed()` returns:

<!-- snippet: web/src/tests/docs/usage/errors.tsx#on-warning -->

```tsx
const log: string[] = []
const logging = await createEngine({
    onWarning: ({ code, message, path }) => {
        log.push(`${code}: ${message} (${path})`)
    },
})
await logging.render(typo)
```

- The callback of a render replaces that of the engine for this render. In `renderMany()` it also gets the `index` of the document.
- It is called once the PDF is finished, before the promise settles or the stream starts.
- If it throws, it gets no further warnings and the render fails with that error; in `renderMany()` only that document fails. So `onWarning: ({ message }) => { throw new Error(message) }` makes a test fail at the first warning.
- `onWarning: () => {}` turns the output in the console off.
- A preview checks the tags only if it shows the PDF itself, so `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` can be missing there.

### Strict mode

`createEngine({ strict: true })` turns `UNKNOWN_CLASS`, `INVALID_VALUE` and `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors. `MISSING_GLYPH` becomes `FONT_NOT_FOUND`, and `UNSUPPORTED_SVG_FEATURE` becomes `UNSUPPORTED_IMAGE`. In tagged documents `UNKNOWN_ROLE` and `MISSING_ALT_TEXT` become `INVALID_DOCUMENT`. `IGNORED_VARIANT`, `NO_EFFECT`, `UNREGISTERED_FONT`, `UNKNOWN_PROPERTY`, `UNKNOWN_OPTION` and `DEBUG_LAYOUT` stay warnings, so components shared with a web UI also render. The `warning` field on a strict-mode error identifies the original warning code.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#strict -->

```tsx
const strict = await createEngine({ strict: true })
let strictCode = ''
let strictWarning = ''
try {
    await strict.render(typo)
} catch (error) {
    // UNSUPPORTED_CLASS for 'pading-4'; IGNORED_VARIANT stays a warning
    if (error instanceof RentnerPdfError) {
        strictCode = error.code
        strictWarning = error.warning ?? '' // 'UNKNOWN_CLASS', the warning it was
    }
}
```

### Wrap diagnostics

`renderDetailed()` also explains page breaks the layout had to make: which node moved to the next page or was forced onto one, on which page (`pageIndex`, from 0: not the printed page number) and why.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#diagnostics -->

```tsx
const { diagnostics } = await engine.renderDetailed(
    <Document>
        <Page size="A5" className="p-page">
            <View className="h-[150mm]" />
            <Keep>
                <Text role="h2">Payment terms</Text>
                <Text>
                    {'Payable within 14 days without deduction. '.repeat(6)}
                </Text>
            </Keep>
        </Page>
    </Document>,
)
// [{ pageIndex: 0, reason: 'KEEP_TOGETHER', path: 'pages[0].children[1]',
//    message: '…', source: { fileName, lineNumber, columnNumber } }]
```

Reasons: `KEEP_WITH_NEXT`, `KEEP_TOGETHER`, `KEEP_TOGETHER_TOO_TALL` (split anyway), `WIDOWS_ORPHANS`, `DOES_NOT_FIT` (also where a table breaks) and `FORCED_OVERSIZE` (taller than a page, overflows).

### See the boxes of the layout

`debugLayout` draws the boxes of the layout over the pages. It shows why something is where it is: which box has too much padding, where a margin comes from, or how wide a column is.

<!-- snippet: web/src/tests/docs/usage/errors.tsx#debug-layout -->

```tsx
const framed = await render(
    <Document>
        <Page className="p-page">
            <View className="mb-4 border p-4">
                <Text>Why is this text here?</Text>
            </View>
        </Page>
    </Document>,
    { debugLayout: true },
)
```

| On the page                                 | Meaning                                                                                                                                    |
| ------------------------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------ |
| Solid line                                  | The edge of a box: blue for `View` and the page, pink for `Text`, purple for tables, rows and cells, cyan for images, SVGs and form fields |
| Green area with a dotted line on the inside | Padding, and the content in the middle. A box with columns has a dotted line around each column                                            |
| Orange area with a dashed line around it    | Margin, without what a page or column break drops. Negative margins and those of `m*-auto` have none                                       |
| Box without a line at the top or bottom     | It goes on on another page or in another column                                                                                            |

- **For all renders:** as an option of [`configurePdf()`](#one-setup-for-all-renders), `createEngine()` or `createWorkerEngine()`, it applies to every render and to the [live preview](#live-preview). `<Document debugLayout>` turns it on for one document. A render wins over its engine, and the engine over the document: `debugLayout: false` of the engine turns off the boxes that a document asks for, but not those of a render option.

<!-- snippet: web/src/tests/docs/usage/debug-layout/pdf.config.ts#config -->

```tsx
import { configurePdf } from '@rentnerkev/pdf'

configurePdf({ debugLayout: process.env.PDF_LAYOUT === '1' })
```

- **The layout stays the same.** The lines lie on top of everything, also where `overflow-hidden` cuts something off. They turn with `rotate-*` and are artifacts in a tagged PDF.
- **Not in a finished document:** the result has a `DEBUG_LAYOUT` warning, also in strict mode. `renderDetailed()` returns it, and [`onWarning`](#warnings) receives it. A document with a [`standard`](#pdfa-and-attachments), such as an e-invoice, fails with `STANDARD_VIOLATION`. Its live preview shows the boxes.

### Raster image diagnostics

`renderDetailed()` returns `imageDiagnostics` for each raster placement in page and drawing order. Each entry gives the zero-based output page, document path, pixel dimensions, horizontal and vertical effective DPI before clipping, and embedding method. `embeddedBytes` includes the encoded image and its soft mask. Repeated placements can share a PDF stream, so the sum of these fields can exceed the image data in the PDF.

## Limits

### Resource limits

Document content, images, fonts, SVGs and letterheads may come from untrusted users. The engine configuration comes from you, and so do the paths in [`file()`](#files-of-your-project). Each render in `renderMany()` receives its own budget. A document that exceeds a budget fails with `LIMIT_EXCEEDED` and the path in the document.

| Limit                                                                         | Option                    | Default       | Guards against                                          |
| ----------------------------------------------------------------------------- | ------------------------- | ------------- | ------------------------------------------------------- |
| Encoded document (IR JSON or React markup)                                    | `maxInputBytes`           | 256 MiB       | Oversized requests                                      |
| Pages, including pages created by overflow                                    | `maxPages`                | 100,000       | Runaway pagination                                      |
| Content nodes, including table rows, cells, text parts and marker assignments | `maxNodes`                | 10,000,000    | Huge trees and page marker state                        |
| Nesting depth below a page                                                    | `maxDepth`                | 60            | Deep recursion                                          |
| Bytes of one `className`, inline CSS value or marker name                     | `maxClassNameBytes`       | 16 KiB        | Expensive style parsing and marker names                |
| Classes in one `className`                                                    | `maxClasses`              | 512           | Expensive class parsing                                 |
| Asset bytes of one render (images, SVGs, PDFs, attachments, table data)       | `maxAssetBytes`           | 256 MiB       | Memory                                                  |
| Pixels of one image, read from its header before decoding                     | `maxImagePixels`          | 100,000,000   | Decompression bombs                                     |
| Combined raster pixels of one render                                          | `maxTotalImagePixels`     | 1,000,000,000 | Cumulative image decoding and memory                    |
| Estimated work of parsing and embedding letterheads                           | `maxLetterheadParseBytes` | 256 MiB       | Expensive object traversal and stream expansion         |
| Elements of one SVG as it will be drawn¹                                      | `maxSvgElements`          | 200,000       | SVG bombs                                               |
| UTF-8 bytes of one paragraph, table cell, or marker value                     | `maxTextBytes`            | 4 MiB         | Shaping memory, including resolved placeholders         |
| Bytes of one font file, packed and unpacked, checked when it is registered    | `maxFontBytes`            | 64 MiB        | Font memory; `createEngine()` or `registerFont()` fails |

¹ The converter counts each expanded element instance, including `<use>` copies and referenced clip geometry. It also charges each style rule, each group of up to 32 path segments or dash entries and each group of up to 32 gradient stops per painted element. All text processed for one SVG shares `maxTextBytes`. Measuring the content of groups for `objectBoundingBox` clip paths has separate budgets of the same sizes, so clipped content is not counted twice.

The total pixel budget counts each referenced asset buffer once, including raster images within SVGs. Repeated uses of the same SVG image node share its decoder and pixel charge. For GIFs and extended WebP images, the engine counts the largest pixel area it reads from the canvas and frame headers. The letterhead budget counts each referenced PDF buffer and the work of embedding each selected page. Cached assets use the same budgets as newly loaded assets. These options work in the native, WebAssembly and worker engines.

- `createEngine({ limits: { maxPages: 500 } })` overrides single limits; absent ones keep their defaults, `Infinity` lifts one. Unknown names throw a `TypeError` and invalid values a `RangeError` before an engine exists.
- `limits: 'unlimited'` lifts every limit above, for trusted batch jobs only.
- Time is not a limit: pass a `signal` (`AbortSignal.timeout(10_000)`), which stops the render at its next page or paragraph with `ABORTED` ([cancellation](#cancellation)). The engine's `threads` bound the CPU a burst of requests can take.

These fixed bounds also apply with `limits: 'unlimited'`.

| Bound                                        | Value                                                                                                                            | Result                                                                      |
| -------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------------- | --------------------------------------------------------------------------- |
| JSON nesting                                 | 128 values                                                                                                                       | `INVALID_DOCUMENT`                                                          |
| React markup nesting, attributes per element | `maxDepth` + 4 levels (at most 256), 32 attributes                                                                               | `LIMIT_EXCEEDED`                                                            |
| Table columns, cell spans                    | 1,000 columns per table; `colSpan` 1–1,000, `rowSpan` 1–65,534                                                                   | `LIMIT_EXCEEDED`; spans `INVALID_DOCUMENT`                                  |
| SVG structure                                | 256 levels of elements, `<use>` copies and gradient references, 16 levels of clip paths. DTDs and reference cycles are rejected. | DTDs and cycles use `UNSUPPORTED_IMAGE`. Depth bounds use `LIMIT_EXCEEDED`. |
| SVG expansion                                | 1,000,000 expanded elements and 1,000,000 path segments and dash entries. An arc emits at most four cubic segments.              | `LIMIT_EXCEEDED`                                                            |
| SVG CSS                                      | 4 MiB of stylesheet text and fixed budgets for selector work and cascaded declarations                                           | `LIMIT_EXCEEDED`                                                            |
| Letterhead PDF structure                     | 128 object levels, 32 filters per decoded stream and 64 MiB per predictor row                                                    | `LIMIT_EXCEEDED`                                                            |
| Attachment names                             | 255 bytes; no `/`, `\`, `:`, control or bidirectional control characters; not `.` or `..`                                        | `INVALID_DOCUMENT`                                                          |
| Metadata                                     | `meta.lang` a BCP 47 tag; no control characters in text fields                                                                   | `INVALID_DOCUMENT`                                                          |
| Theme CSS (`themeFromCss()`, `theme`)        | 4 MiB and 50,000 custom properties per stylesheet, 16 nesting levels, 256 stylesheets, 10,000 JS overrides                       | `INVALID_THEME` warnings; the rest is ignored                               |
| Resolved theme variables                     | 16 KiB per value, 1,024 substitutions per value, and 16 MiB across retained variable names and values                            | `INVALID_THEME` warnings                                                    |
| Table number formats                         | 256 bytes per prefix, suffix, decimal separator, or group separator                                                              | `LIMIT_EXCEEDED`                                                            |
| Theme files (`themeFromCssFile()`)           | 64 files, 16 import levels, 256 imports per file, 4 MiB per file, 16 MiB in all; 100 warnings                                    | `INVALID_THEME` warnings; a missing entry file throws                       |

The letterhead preflight checks object nesting, cross-reference data, stream expansion and page tree work before opening the PDF. The engine checks each selected page's content before embedding it. It rejects encrypted and unreadable PDFs with `UNSUPPORTED_IMAGE`. Structural limits also apply when the preflight cannot bound an ambiguous object stream, such as a filter defined through an indirect reference.

The engine never performs network or file I/O: images, fonts, SVGs and PDFs arrive as bytes, all but the PDFs also as `data:` URLs, SVGs load nothing outside their markup, and links accept only `#id`, `http:`, `https:`, `mailto:` and `tel:`. [SECURITY.md](../SECURITY.md) explains how to report a vulnerability.

### Not supported yet

| Area         | Not supported in this release                                                                                                                                                                                                                                                                                                                                     |
| ------------ | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| Text         | Vertical text; `whitespace-break-spaces` (parsed, rendering planned)                                                                                                                                                                                                                                                                                              |
| Typography   | System fonts, hyphenation of right-to-left text and inside ligatures or cursive and Indic scripts, language-specific CJK font selection, and Dutch hyphenation in the npm builds (an optional Rust feature)                                                                                                                                                       |
| Layout       | Boxes in a line of text other than [labels](#labels-in-a-text): `inline` and `inline-block` lay out as blocks; columns inside of columns, lines between columns and boxes across them; baseline alignment in table cells and to the last baseline; `collapse`                                                                                                     |
| Graphics     | 3D transforms; text shadows and filters; `transform-box` in SVG; repeating gradients and gradient text; barcodes other than QR codes, such as EAN and Code 128 (pass them to `Svg`)                                                                                                                                                                               |
| Standards    | PDF/UA-2; PDF/UA-1 with PDF/A-1 or PDF/A-4; PDF/A files as attachments in PDF/A-2; Factur-X / ZUGFeRD in PDF/A-4, ZUGFeRD 1.0 and 2.0, Order-X; searchable text in letterheads of PDF/A and PDF/UA documents (drawn as outlines); letterheads in PDF/A and PDF/UA documents on the WebAssembly engine                                                             |
| PDF features | Highlights and other annotations besides links, form fields and [notes](#notes)                                                                                                                                                                                                                                                                                   |
| Output       | Streaming pages while they are rendered (`renderToStream()` writes the whole document first)                                                                                                                                                                                                                                                                      |
| Runtimes     | Edge runtimes other than Cloudflare Workers with Wrangler (Next.js' edge runtime, Nitro's `cloudflare-*` presets); bundler plugins other than the one for Vite that serve the engine files in browser builds ([manual setup](#copy-the-engine-files)); React components in `render()` of a worker engine, where `usePdf()` and the components beside it take them |

Open [milestones](https://github.com/RentnerKev/RentnerPDF/milestones) track planned work.

## Performance

- **Reuse one engine** per process. It keeps fonts, parsed class strings (up to 8,192 distinct strings), shaped text runs and decoded images between renders, and owns the threads. Creating an engine per request repeats that work.
- **Render many documents with `renderMany()`** on the native backend. The engine renders `threads` documents at once (one per core by default) and shapes the paragraphs of a large document in parallel; parallel `render()` calls share the same threads, so a busy server never oversubscribes its cores. `engine.stats()` shows the renders in progress and waiting, and the cache hits:

<!-- snippet: web/src/tests/docs/usage/performance.tsx#batch -->

```tsx
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine() // once per process, not per request

// renderMany keeps the engine's threads busy and memory bounded; with
// stopOnError the first failure ends the batch, so every result rendered.
const pdfs: Uint8Array[] = []
for await (const { pdf } of engine.renderMany(
    customers.map((customer) => <Statement customer={customer} />),
    { stopOnError: true },
)) {
    pdfs.push(pdf)
}
```

- **Large tables:** use `<Table data columns>` instead of thousands of `Row`/`Cell` elements, on both JSX paths.
- **Images:** pass the same buffer or `data:` URL for a repeated logo; the cache (`cache.imageBytesMax`) decodes it once per engine.
- **React:** `NODE_ENV=production`; load data with `use()` before or during the render, not in effects. The own runtime adds less to a render than React (S14 in the [benchmarks](../benchmarks/README.md)).
- **Repeated texts:** labels and table values that repeat are shaped once per engine (`cache.shapedRunsMax`); the gain is small, as shaping is a small part of a render.
- **WebAssembly** blocks its thread while rendering; in browsers, render in a Web Worker ([browser preview](#browser-preview)).

The [benchmark report](benchmarks.md) records the inputs, runners and results for the published measurements.

## Playground

`bun run playground:dev` builds a local web app, serves it on `http://127.0.0.1:4173`, rebuilds it on changes and reloads open pages; `bun run playground:build` writes a static build to `web/playground/dist` that works below any path. It is a TypeScript editor with examples (invoice, report, data table, factories) and completion of the package's exports, a live PDF preview rendered by the WebAssembly engine in a Web Worker (`usePdf` with `createWorkerEngine`), and the render's errors, warnings and wrap diagnostics. Each problem names the file and line it comes from (JSX elements carry them through the development JSX transform); a click moves the editor there. It needs `bun run build:wasm` first.

The editor holds one module that imports from `@rentnerkev/pdf` (own JSX runtime and factories; not `@rentnerkev/pdf/react` or other packages) and has a default export: a `Document` element, a factory document or a component without props. The page transpiles it, evaluates it as a module and renders it in the worker, so the editor stays responsive during large renders.

`bun run playground:dev -- --file <path>` also previews an application's own document file with its imports: the development server rebuilds it when one of its files changes, and the preview renders again. Details are in the [playground notes](../web/playground/README.md).

## Local documentation for tools

`@rentnerkev/pdf/ai` gives local Node.js and Bun scripts, editors and AI agents read-only access to the installed version: this guide, the README, selected manifest fields and the public TypeScript declarations. It uses `node:fs`, never loads an engine, React or another entry, makes no network requests and needs no MCP runtime. Keep it in tooling code, outside browser bundles.

<!-- snippet: web/src/tests/docs/usage/ai.ts#ai -->

```ts
import {
    getPackageApi,
    getPackageDocumentation,
    getPackageExamples,
    getPackageInfo,
    searchPackageDocumentation,
} from '@rentnerkev/pdf/ai'

console.log(getPackageInfo().version)
console.log(getPackageDocumentation('usage').content)
console.log(getPackageDocumentation('readme').path)
console.log(getPackageApi({ subpath: './react', symbol: 'renderToPdf' }))
console.log(searchPackageDocumentation('createEngine'))
console.log(getPackageExamples())
```

- `getPackageDocumentation()` defaults to `usage`; only `usage` and `readme` are accepted.
- `getPackageApi()` reads the declarations of every public typed entry (`.`, `./react`, `./viewer` and the others) and their local dependencies, excluding `/ai`. Optional `subpath` and `symbol` validate a public export; they do not trim the declarations to one symbol. Callers cannot pass file paths.
- `searchPackageDocumentation()` is literal and case-insensitive and returns paths, one-based line numbers and the matching lines. `getPackageExamples()` returns the fenced code blocks of this guide as language/code pairs.
- Results describe the installed version. The [RentnerPackages website](https://packages.rentner.dev/docs/pdf) serves its documentation snapshot through a read-only MCP server (`https://packages.rentner.dev/mcp`) and [llms.txt](https://packages.rentner.dev/llms.txt); compare its version with yours before you use its examples.
