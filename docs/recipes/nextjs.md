# Next.js

CI uses Next.js 16.5.0 (Turbopack) and React 19.3.1 in the [Next.js fixture](../../tests/e2e/fixtures/nextjs). It runs the standalone server away from the project and renders an App Router route and a Pages Router API route on the native and WebAssembly engines. The [example app](../../examples/nextjs/README.md) with the PDF viewer and the live preview runs in Chromium and Firefox with the same packages. `next dev` was checked locally on Windows with Next.js 16.5.0.

## Install and configuration

```sh
bun add @rentnerkev/pdf
```

`next.config.ts`:

<!-- snippet: examples/nextjs/next.config.ts -->

```ts
import type { NextConfig } from 'next'

const config: NextConfig = {
    // The server loads the native engine from node_modules at runtime.
    serverExternalPackages: ['@rentnerkev/pdf'],
}

export default config
```

Keep `@rentnerkev/pdf` external so Next.js loads the native binary from the installed platform package at runtime. File tracing copies the SDK, fonts, WebAssembly engine and the installed addon into standalone or serverless output.

## Deployment target

Install dependencies on the deployment target so the package manager selects the correct optional package. For example, a Linux x64 deployment using glibc installs `@rentnerkev/pdf-linux-x64-gnu`. If the addon is unavailable, `backend: 'auto'` falls back to the bundled WebAssembly engine and `backend: 'native'` reports the missing binding.

## App Router route handler

The route can build the PDF with RentnerPDF's factories using the app's existing TypeScript configuration. Save this example as `app/invoices/[number]/route.ts`.

<!-- not-checked: CI runs the route of the fixture, which uses the own JSX runtime -->

```ts
import {
    createEngine,
    document,
    page,
    pageNumber,
    text,
    totalPages,
    type Engine,
} from '@rentnerkev/pdf'

let engine: Promise<Engine> | undefined

export async function GET(
    _request: Request,
    { params }: { params: Promise<{ number: string }> },
): Promise<Response> {
    const { number } = await params
    const invoice = document({ title: `Rechnung ${number}`, lang: 'de-DE' }, [
        page(
            {
                size: 'A4',
                className: 'p-[20mm]',
                footer: text({ className: 'text-right text-[8pt]' }, [
                    'Seite ',
                    pageNumber(),
                    ' von ',
                    totalPages(),
                ]),
            },
            [text({ className: 'text-xl font-bold' }, `Rechnung ${number}`)],
        ),
    ])
    engine ??= createEngine()
    const pdf = await (await engine).render(invoice)
    return new Response(pdf, { headers: { 'content-type': 'application/pdf' } })
}
```

React PDF components that use no hooks or context can also render in a route handler with `renderToPdf()` from `@rentnerkev/pdf/react`.

## React with hooks: Pages Router API route

PDF components that use React hooks, context or `use()` belong in a Pages Router API route, which runs with the app's React. `pages/api/invoices/[number].ts`:

<!-- not-checked: shortened; CI runs the API route of the fixture -->

```ts
import type { NextApiRequest, NextApiResponse } from 'next'
import { createElement } from 'react'
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { renderToPdf } from '@rentnerkev/pdf/react'
import { InvoiceDocument } from '../../../pdf/invoice.tsx'

let engine: Promise<Engine> | undefined

export default async function handler(
    request: NextApiRequest,
    response: NextApiResponse,
) {
    const number = String(request.query.number)
    const pdf = await renderToPdf(
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { engine: await (engine ??= createEngine()), timeoutMs: 10_000 },
    )
    response.setHeader('content-type', 'application/pdf')
    response.send(Buffer.from(pdf.buffer, pdf.byteOffset, pdf.byteLength))
}
```

**The pitfall:** React hooks in an App Router route handler. The build rejects `createContext` there ("only available in Client Components"), and `use()` or other hooks fail at render time with `TypeError: Cannot read properties of null (reading 'use')`: the route's components run on Next.js' server-components React, while `renderToPdf` renders with `react-dom/static` from `node_modules`. For hook-based PDF components, use the Pages Router API route above.

## PDF viewer and live preview

The code below comes from the [example app](../../examples/nextjs/README.md), which you can run and copy from. Client pages that import `@rentnerkev/pdf/react` need Turbopack, the default bundler of Next.js 16.

### Pages from the server

`PdfPreview` shows the pages of a document while its data changes. This route lays them out with the native engine, so the browser loads no WebAssembly. `app/api/invoice-preview/route.ts`:

<!-- snippet: examples/nextjs/src/app/api/invoice-preview/route.ts -->

```ts
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { z } from 'zod'
import { invoiceDocument } from '@/pdf/invoice-document'
import { invoiceDraft } from '@/pdf/invoice-draft'

const previewBody = z.object({ draft: invoiceDraft, request: z.string() })

// One engine per server process, shared by all requests.
let engine: Promise<Engine> | undefined
function pdfEngine(): Promise<Engine> {
    return (engine ??= createEngine({ limits: { maxPages: 50 } }))
}

// In your app, check the session and limit the rate of requests here.
export async function POST(httpRequest: Request): Promise<Response> {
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

The client asks it for the pages:

<!-- snippet: examples/nextjs/src/pdf/render-on-server.ts -->

```ts
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from './invoice-draft'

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

A client component (`'use client'`) shows them with `<PdfPreview input={draft} render={renderOnServer} toolbar />`. The server renders its `fallback`. The download in the toolbar gets the PDF from the same route, so both use `invoiceDocument()`.

The route does the work of a PDF export and receives drafts that can hold personal data. The example lists [what to check before you go live](../../examples/nextjs/README.md#before-you-go-live).

### Pages from the browser

The same component can render with the WebAssembly engine in a Web Worker:

<!-- snippet: examples/nextjs/src/pdf/render-in-browser.ts -->

```ts
import { createWorkerEngine, type WorkerEngine } from '@rentnerkev/pdf'
import type { PreviewRenderOptions } from '@rentnerkev/pdf/react'
import { invoiceDocument } from './invoice-document'
import type { InvoiceDraft } from './invoice-draft'

// One engine per browser tab, started by the first render. Next.js serves
// the worker, the WebAssembly and the default fonts with the app.
let engine: Promise<WorkerEngine> | undefined
function pdfEngine(): Promise<WorkerEngine> {
    return (engine ??= createWorkerEngine({
        worker: new Worker(new URL('./pdf.worker.ts', import.meta.url), {
            type: 'module',
        }),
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

<!-- snippet: examples/nextjs/src/pdf/pdf.worker.ts -->

```ts
import { serveRenderWorker } from '@rentnerkev/pdf'

serveRenderWorker()
```

Turbopack serves the worker, the WebAssembly engine and the default fonts with the app. There is nothing to copy and no `assetBaseUrl` to set. The browser loads them when the first preview renders.

### An existing PDF

`app/viewer/page.tsx`:

<!-- snippet: examples/nextjs/src/app/viewer/page.tsx -->

```tsx
'use client'

import dynamic from 'next/dynamic'

// The viewer needs the browser. `ssr: false` works with a file of the app,
// not with `import('@rentnerkev/pdf/viewer')` itself.
const SampleViewer = dynamic(() => import('@/features/sample-viewer'), {
    ssr: false,
})

export default function ViewerPage() {
    return <SampleViewer />
}
```

`features/sample-viewer/index.tsx`:

<!-- snippet: examples/nextjs/src/features/sample-viewer/index.tsx -->

```tsx
import { PdfViewer } from '@rentnerkev/pdf/viewer'

export default function SampleViewer() {
    return <PdfViewer source="/sample.pdf" className="h-full w-full" />
}
```

**The pitfall:** `PdfViewer` or `usePdf()` in a component that Next.js also renders on the server. The build fails with `TypeError: Cannot read properties of null (reading 'useRef')`, because packages in `serverExternalPackages` load React from `node_modules` while Next.js renders with its own copy. Load such a component with `next/dynamic` and `ssr: false` as above, from a file of your app: Turbopack cannot do this with `import('@rentnerkev/pdf/viewer')` itself. `PdfPreview` needs no `ssr: false`.
