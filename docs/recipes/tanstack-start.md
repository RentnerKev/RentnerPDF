# TanStack Start

A DIN 5008 invoice as React components next to the app's own components, with the app's `cn()` and Tailwind tokens, served by a server route or a server function. The [fixture](../../tests/e2e/fixtures/tanstack-start) tests TanStack Start 1.170.1, React 19.3.1, Vite 8.4.1, Nitro 3.0.261103-rc and Tailwind CSS 4.3.5 on Linux and Windows. CI runs both Nitro presets away from the project with the matching native package and WebAssembly, and checks `vite dev`. The [example app](../../examples/tanstack-start/README.md) adds the [PDF viewer and a live preview](#pdf-viewer-and-live-preview); CI runs it in Chromium and Firefox.

## Install

```sh
bun add @rentnerkev/pdf clsx tailwind-merge
```

## Configuration

Add the plugin to `vite.config.ts`, before the framework plugins. It is **experimental**: it follows Nitro's module API, which still changes quickly, so it is exempt from SemVer in 1.x until promoted.

<!-- snippet: tests/e2e/fixtures/tanstack-start/vite.config.ts -->

```ts
import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

// The deployment preset comes from NITRO_PRESET (node-server, bun, …).
export default defineConfig({
    plugins: [
        rentnerPdf(),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
```

**The pitfall it fixes:** Nitro bundles the server's dependencies into `.output/server` and copies only packages it knows to need their files (such as `sharp`). Without the plugin it bundles `@rentnerkev/pdf` as well: `vite build` succeeds and `vite dev` works, but the built server answers with "Cannot read the default fonts bundled with @rentnerkev/pdf", and the native addon resolves only while `.output` sits inside the project. `rentnerPdf()` adds `@rentnerkev/pdf`, `react` and `react-dom` to Nitro's `traceDeps`, so they stay external and land with the fonts and native binaries in `.output/server/node_modules`. React belongs in the list: with only RentnerPDF external, the app's components and `react-dom/static` use two copies of React, and the first hook fails with `Cannot read properties of null (reading 'use')`. Without the plugin, configure the same yourself: `nitro({ traceDeps: ['@rentnerkev/pdf', 'react', 'react-dom'] })`.

The plugin also checks what `vite build` puts into the client bundle: when `createEngine()`, `render()`, `renderToPdf()` or `renderXmlInvoice()` survive tree shaking in browser code, the build fails and names the module (`src/routes/admin.tsx imports the RentnerPDF engine … into a client bundle`) instead of shipping an engine the browser cannot load. Client code may import components, factories, the `tailwind-merge` config, `usePdf()`, `<PdfPreview>` and `createWorkerEngine()` from the package, and a render worker's own bundle may hold the engine. Server routes and server functions are safe: TanStack Start removes them and their imports from the client bundle. A page that renders with WebAssembly on the page on purpose needs `rentnerPdf({ client: 'allow' })` ([browser preview](../usage.md#browser-preview)). The worker engine of a [live preview](#pages-from-the-browser) renders in its own bundle and needs no option. `@rentnerkev/pdf/node` and `@rentnerkev/pdf/ai` fail in client code already when they are imported, also with that option; type-only imports are fine.

## Shared `cn()` and tokens

`src/lib/cn.ts`, used by the web UI and the PDFs:

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/lib/cn.ts#cn -->

```ts
import {
    rentnerPdfMergeConfig,
    type RentnerPdfClassGroupId,
} from '@rentnerkev/pdf'
import { clsx, type ClassValue } from 'clsx'
import { extendTailwindMerge } from 'tailwind-merge'

const twMerge = extendTailwindMerge<RentnerPdfClassGroupId>(
    rentnerPdfMergeConfig,
)

export function cn(...inputs: ClassValue[]): string {
    return twMerge(clsx(inputs))
}
```

`src/styles.css` gets one line for IntelliSense and the print utilities; the app's `@theme` tokens become PDF tokens:

```css
@import 'tailwindcss';
@import '@rentnerkev/pdf/tailwind.css';

@theme {
    --color-brand: #0f766e;
}
```

For completions in `cn()` and the table props, add to `.vscode/settings.json`: `"tailwindCSS.classFunctions": ["cn", "clsx", "twMerge"]` and `"tailwindCSS.classAttributes": ["class", "className", "rowClassName", "headerClassName", "cellClassName"]`. The `className` keys inside objects (data-table `columns`, `totals`, `runningTotals`) need `"tailwindCSS.experimental.classRegex": ["[cC]lassName:\\s*['\"]([^'\"]*)"]` as well.

## The engine

`src/server/pdf-engine.ts`:

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/server/pdf-engine.ts#engine -->

```ts
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

let engine: Promise<Engine> | undefined

// One engine per server process, created on first use.
export function pdfEngine(): Promise<Engine> {
    return (engine ??= themeFromCssFile('src/styles.css').then((theme) =>
        createEngine({ theme }),
    ))
}
```

`themeFromCssFile()` reads the CSS and its `@rentnerkev/*` imports at run time, relative to the working directory: right for `vite dev` and for servers started from the project directory. When only `.output` is deployed, read the CSS at build time instead; Vite inlines it into the server bundle:

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/server/pdf-engine-build-time.ts#engine -->

```ts
import { createEngine, themeFromCss, type Engine } from '@rentnerkev/pdf'
import appCss from '../styles.css?raw'

let engine: Promise<Engine> | undefined

export function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({
        theme: themeFromCss(appCss, { source: 'src/styles.css' }),
    }))
}
```

`themeFromCss()` does not follow `@import`s (it lists them in `engine.themeWarnings`), so keep the tokens the PDFs use in that file.

## The document

`src/pdf/invoice.tsx`, a React component like any other: hooks, context and `use()` work.

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/pdf/invoice.tsx#document -->

```tsx
import { numberFormat, type TableColumn } from '@rentnerkev/pdf'
import {
    Document,
    Footer,
    Page,
    PageNumber,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf/react'
import { use } from 'react'
import { cn } from '../lib/cn.ts'
import type { Invoice, InvoiceItem } from './invoice-data.ts'
import logo from './logo.svg?raw'

const euro = numberFormat('de-DE', 'EUR')

const columns = [
    { key: 'position', header: 'Pos.', width: '12mm' },
    { key: 'description', header: 'Beschreibung', width: '1fr' },
    {
        key: 'amountCents',
        header: 'Gesamt',
        width: '28mm',
        align: 'right',
        format: euro,
        sum: true,
    },
] satisfies TableColumn<InvoiceItem>[]

export function InvoiceDocument({ invoice }: { invoice: Promise<Invoice> }) {
    const data = use(invoice)
    return (
        <Document title={`Rechnung ${data.number}`} lang="de-DE">
            <Page
                size="A4"
                className="pt-[45mm] pr-[20mm] pb-[12mm] pl-[25mm] text-[10pt] text-ink"
            >
                <View className="absolute top-[15mm] right-[20mm] left-[25mm] flex flex-row items-center gap-3 border-b-2 border-brand pb-2">
                    <Svg src={logo} alt="Logo" className="size-[10mm]" />
                    <Text className="text-2xl font-bold text-brand">
                        Beispiel GmbH
                    </Text>
                </View>
                <View className="h-[45mm] w-[85mm]">
                    <Text>{data.recipient.join('\n')}</Text>
                </View>
                <Text
                    role="h1"
                    className={cn('font-bold', data.overdue && 'text-red-700')}
                >
                    Rechnung {data.number}
                </Text>
                <Table
                    data={data.items}
                    columns={columns}
                    className="mt-[4.23mm] text-[9pt]"
                    headerClassName="border-b border-brand font-bold"
                    rowClassName="odd:bg-gray-50"
                    runningTotals="Übertrag"
                    totals="Nettobetrag"
                />
                <Footer className="text-right text-[7pt] text-gray-600">
                    <Text>
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                </Footer>
            </Page>
        </Document>
    )
}
```

`Invoice`, `InvoiceItem` and `loadInvoice()` are the app's own types and data access. The fixture's [`invoice.tsx`](../../tests/e2e/fixtures/tanstack-start/src/pdf/invoice.tsx) is the complete, tested version (address field, VAT, totals, context).

Vite puts the logo into the server bundle, because a path for `readFile` breaks when only `.output` is deployed. `?raw` gives an SVG as markup. For a photo or a font, `?inline` gives a `data:` URL, which `<Image src>` and `createEngine({ fonts })` take as it is:

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/pdf/team-photo.tsx#photo -->

```tsx
import { Image } from '@rentnerkev/pdf/react'
import photo from './photo.jpg?inline'

export function TeamPhoto() {
    return <Image src={photo} alt="Unser Team" className="w-[35mm]" />
}
```

## Server route

`src/server/invoice-pdf.ts` renders the document into a response:

<!-- snippet: web/src/tests/docs/recipes/tanstack-start/server/invoice-pdf.ts#response -->

```ts
import { pdfResponse } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { loadInvoice } from '../pdf/invoice-data.ts'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { pdfEngine } from './pdf-engine.ts'

export async function invoicePdfResponse(
    request: Request,
    number: string,
): Promise<Response> {
    return pdfResponse(
        request,
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        {
            engine: await pdfEngine(),
            filename: `${number}.pdf`,
            timeoutMs: 10_000,
        },
    )
}
```

`src/routes/api/invoices/$number.ts` answers `GET /api/invoices/RE-2026-0042`:

<!-- snippet: tests/e2e/fixtures/tanstack-start/src/routes/api/invoices/$number.ts -->

```ts
import { createFileRoute } from '@tanstack/react-router'
import { invoicePdfResponse } from '../../../server/invoice-pdf.ts'

export const Route = createFileRoute('/api/invoices/$number')({
    server: {
        handlers: {
            GET: ({ request, params }) =>
                invoicePdfResponse(request, params.number),
        },
    },
})
```

## Server function

The same response from a server function the page calls (`createServerFn` handlers may return a `Response`), `src/server/invoice-functions.ts`:

<!-- snippet: tests/e2e/fixtures/tanstack-start/src/server/invoice-functions.ts -->

```ts
import { createServerFn } from '@tanstack/react-start'
import { getRequest } from '@tanstack/react-start/server'
import { invoicePdfResponse } from './invoice-pdf.ts'

/** The same PDF through a server function, called from the page. */
export const getInvoicePdf = createServerFn({ method: 'GET' })
    .validator((number: string) => number)
    .handler(({ data }) => invoicePdfResponse(getRequest(), data))
```

## PDF viewer and live preview

The code below comes from the [example app](../../examples/tanstack-start/README.md), which you can run and copy from. CI builds it with the `node-server` preset and tests it in Chromium and Firefox.

### Pages from the server

`PdfPreview` shows the pages of a document while its data changes. A server route lays them out with the native engine, so the browser loads no WebAssembly. `src/server/invoice-preview.ts`:

<!-- snippet: examples/tanstack-start/src/server/invoice-preview.ts -->

```ts
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { z } from 'zod'
import { invoiceDocument } from '../pdf/invoice-document.ts'
import { invoiceDraft } from '../pdf/invoice-draft.ts'

const previewBody = z.object({ draft: invoiceDraft, request: z.string() })

// One engine per server process, shared by all requests.
let engine: Promise<Engine> | undefined
function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({ limits: { maxPages: 50 } }))
}

/** Lays out the pages of the posted draft that the preview asks for. */
export async function invoicePreview(httpRequest: Request): Promise<Response> {
    const json: unknown = await httpRequest.json().catch(() => undefined)
    const body = previewBody.safeParse(json)
    if (!body.success) return new Response('Invalid invoice', { status: 400 })

    const { draft, request } = body.data
    const pdf = await pdfEngine()
    const preview = await pdf.renderPreview(invoiceDocument(draft), {
        request,
        signal: httpRequest.signal,
    })
    // A draft can hold personal data, so nothing may cache its pages.
    return new Response(preview, { headers: { 'cache-control': 'no-store' } })
}
```

`src/routes/api/invoice-preview.ts` answers `POST /api/invoice-preview` with it:

<!-- snippet: examples/tanstack-start/src/routes/api/invoice-preview.ts -->

```ts
import { createFileRoute } from '@tanstack/react-router'
import { invoicePreview } from '../../server/invoice-preview.ts'

// In your app, check the session and limit the rate of requests here.
export const Route = createFileRoute('/api/invoice-preview')({
    server: {
        handlers: {
            POST: ({ request }) => invoicePreview(request),
        },
    },
})
```

The client asks it for the pages:

<!-- snippet: examples/tanstack-start/src/pdf/render-on-server.ts -->

```ts
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from './invoice-draft.ts'

/** The preview route lays out the pages. The browser loads no WebAssembly. */
export function renderOnServer(
    draft: InvoiceDraft,
    { request, signal }: PreviewRenderOptions,
) {
    return fetch('/api/invoice-preview', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: JSON.stringify({ draft, request }),
        signal,
    })
}
```

A page shows them with `<PdfPreview input={draft} render={renderOnServer} toolbar />`. The server renders its `fallback`. The download in the toolbar gets the PDF from the same route, so both use `invoiceDocument()`.

The route does the work of a PDF export and receives drafts that can hold personal data. The example lists [what to check before you go live](../../examples/tanstack-start/README.md#before-you-go-live).

### Pages from the browser

The same component can render with the WebAssembly engine in a Web Worker:

<!-- snippet: examples/tanstack-start/src/pdf/render-in-browser.ts -->

```ts
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document.ts'
import type { InvoiceDraft } from './invoice-draft.ts'

// One engine per browser tab, started by the first render. Vite bundles the
// worker; `rentnerPdfAssets()` in vite.config.ts serves the WebAssembly
// engine and the default fonts under /rentnerpdf/.
let engine: Promise<WorkerEngine> | undefined
function pdfEngine(): Promise<WorkerEngine> {
    return (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
        assetBaseUrl: '/rentnerpdf/',
    }))
}

/** A Web Worker lays out the pages. The draft never leaves the browser. */
export async function renderInBrowser(
    draft: InvoiceDraft,
    options: PreviewRenderOptions,
) {
    return (await pdfEngine()).renderPreview(invoiceDocument(draft), options)
}
```

The worker, `pdf.worker.ts`:

<!-- snippet: examples/tanstack-start/src/pdf/pdf.worker.ts -->

```ts
import { serveRenderWorker } from '@rentnerkev/pdf'

serveRenderWorker()
```

Vite bundles the worker, but not the files its engine loads at run time: the WebAssembly engine and the default fonts. A small plugin serves them from the installed package under `/rentnerpdf/`, the `assetBaseUrl` above, in `vite dev` and as files of the build. `rentnerpdf-assets.ts`:

<!-- snippet: examples/tanstack-start/rentnerpdf-assets.ts -->

```ts
import { readdirSync, readFileSync } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { createRequire } from 'node:module'
import { dirname, extname, join } from 'node:path'
import type { Connect, Plugin } from 'vite'

// The worker engine loads the WebAssembly engine and the default fonts at
// run time from its `assetBaseUrl`. Vite does not copy them, so this plugin
// serves them from the installed package under /rentnerpdf/: from
// node_modules in `vite dev`, and as files of the client build. They always
// match the installed version.

const contentTypes: Readonly<Record<string, string>> = {
    '.js': 'text/javascript',
    '.wasm': 'application/wasm',
    '.ttf': 'font/ttf',
}

/** The engine files of the installed package, by their path under /rentnerpdf/. */
function engineFiles(root: string): Map<string, string> {
    const manifest = createRequire(join(root, 'package.json')).resolve(
        '@rentnerkev/pdf/package.json',
    )
    const dist = join(dirname(manifest), 'dist')
    const files = new Map<string, string>()
    function add(folder: string, name: string) {
        files.set(`${folder}/${name}`, join(dist, folder, name))
    }
    // The viewer's files in wasm/pkg are part of the bundle already.
    for (const name of readdirSync(join(dist, 'wasm/pkg')))
        if (name.startsWith('rentnerpdf_wasm')) add('wasm/pkg', name)
    for (const name of readdirSync(join(dist, 'fonts'))) add('fonts', name)
    return files
}

/** Answers `vite dev` requests for the files; others pass on. */
function serveFiles(
    files: ReadonlyMap<string, string>,
): Connect.NextHandleFunction {
    return (request, response, next) => {
        // Mounted on /rentnerpdf/, so the URL is the file's path.
        const file = files.get(request.url?.slice(1).split('?')[0] ?? '')
        if (file === undefined) return next()
        const type = contentTypes[extname(file)] ?? 'application/octet-stream'
        response.setHeader('content-type', type)
        readFile(file).then((bytes) => response.end(bytes), next)
    }
}

export function rentnerPdfAssets(): Plugin {
    let files = new Map<string, string>()
    return {
        name: 'rentnerpdf-assets',
        configResolved(config) {
            files = engineFiles(config.root)
        },
        configureServer(server) {
            server.middlewares.use('/rentnerpdf/', serveFiles(files))
        },
        generateBundle() {
            if (this.environment.config.consumer !== 'client') return
            for (const [path, file] of files)
                this.emitFile({
                    type: 'asset',
                    fileName: `rentnerpdf/${path}`,
                    source: readFileSync(file),
                })
        },
    }
}
```

`vite.config.ts` adds it next to `rentnerPdf()`:

<!-- snippet: examples/tanstack-start/vite.config.ts -->

```ts
import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'
import { rentnerPdfAssets } from './rentnerpdf-assets.ts'

export default defineConfig({
    plugins: [
        // Keeps the engine on the server and out of the pages.
        rentnerPdf(),
        // The files of the WebAssembly engine for /editor/local.
        rentnerPdfAssets(),
        tailwindcss(),
        tanstackStart(),
        nitro(),
        viteReact(),
    ],
})
```

**The pitfall it fixes:** without the files, `vite build` succeeds, and the first preview fails in the browser with `Cannot read the default fonts from http://…/rentnerpdf/fonts/`. The Vite plugin's client check allows `createWorkerEngine()` on the page and the engine in the worker's own bundle, so the editor needs no `rentnerPdf({ client: 'allow' })`.

### An existing PDF

`src/routes/viewer.tsx`:

<!-- snippet: examples/tanstack-start/src/routes/viewer.tsx -->

```tsx
import { createFileRoute } from '@tanstack/react-router'
import { SampleViewer } from '../features/sample-viewer/index.tsx'

// The server renders the viewer's frame; the browser opens the PDF.
export const Route = createFileRoute('/viewer')({ component: SampleViewer })
```

`src/features/sample-viewer/index.tsx`:

<!-- snippet: examples/tanstack-start/src/features/sample-viewer/index.tsx -->

```tsx
import { PdfViewer } from '@rentnerkev/pdf/viewer'

export function SampleViewer() {
    return <PdfViewer source="/sample.pdf" className="h-full w-full" />
}
```

`PdfViewer` and `PdfPreview` need no `ssr: false`: `rentnerPdf()` keeps React external, so the server renders them with the app's React. Vite emits the viewer's worker and WebAssembly from the package's `new URL(…, import.meta.url)` references, in `vite dev` and in the build.

## Deployment

- Install dependencies and run `vite build` on the deployment platform with its preset (`node-server`, `bun`, or `NITRO_PRESET=…`). `NITRO_PRESET` applies only when the config sets no `preset`. Nitro traces the installed platform package, fonts and WebAssembly into `.output/server/node_modules`.

- Run each output with its own runtime: `node-server` with Node.js, `bun` with Bun. The plugin keeps `react-dom` external, and Bun resolves `react-dom/server` to `server.bun.js`, which the `node-server` output does not contain (`Cannot find package 'react-dom'`).
- Cloudflare and other edge presets are not supported yet (see [Cloudflare Workers](cloudflare-workers.md)).
- Run the server with `NODE_ENV=production`: React's development build renders several times slower.
