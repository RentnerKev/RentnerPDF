# TanStack Start

A DIN 5008 invoice as React components next to the app's own components, with the app's `cn()` and Tailwind tokens, served by a server route or a server function. Verified with TanStack Start 1.169.7, React 19.3.1, Vite 8.3.8, Nitro 3.0.261103-rc and Tailwind CSS 4.3.5: in CI on Linux and Windows with the fixture in [`.github/fixtures/tanstack-start`](../../.github/fixtures/tanstack-start) (Nitro `node-server` output with only the host's native binding and `bun` output with all of them, each run away from the project, and `vite dev`).

## Install

```sh
bun add @rentnerkev/pdf clsx tailwind-merge
```

## Configuration

Add the plugin to `vite.config.ts`, before the framework plugins. It is **experimental**: it follows Nitro's module API, which still changes quickly, so it is exempt from SemVer in 1.x until promoted.

```ts
import { rentnerPdf } from '@rentnerkev/pdf/vite'
import tailwindcss from '@tailwindcss/vite'
import { tanstackStart } from '@tanstack/react-start/plugin/vite'
import viteReact from '@vitejs/plugin-react'
import { nitro } from 'nitro/vite'
import { defineConfig } from 'vite'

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

The plugin also checks what `vite build` puts into the client bundle: when `createEngine()`, `render()` or `renderToPdf()` survive tree shaking in browser code, the build fails and names the module (`src/routes/admin.tsx imports the RentnerPDF engine … into a client bundle`) instead of shipping an engine the browser cannot load. Client code may import components, factories, the `tailwind-merge` config, `usePdf()`, `<PdfPreview>` and `createWorkerEngine()` from the package, and a render worker's own bundle may hold the engine. Server routes and server functions are safe: TanStack Start removes them and their imports from the client bundle. A page that renders with WebAssembly in the browser on purpose needs `rentnerPdf({ client: 'allow' })` ([browser preview](../usage.md#browser-preview)). `@rentnerkev/pdf/node` and `@rentnerkev/pdf/ai` fail in client code already when they are imported, also with that option; type-only imports are fine.

## Shared `cn()` and tokens

`src/lib/cn.ts`, used by the web UI and the PDFs:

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

export const cn = (...inputs: ClassValue[]): string => twMerge(clsx(inputs))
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

```ts
import { createEngine, type Engine } from '@rentnerkev/pdf'
import { themeFromCssFile } from '@rentnerkev/pdf/node'

let engine: Promise<Engine> | undefined

// One engine per server process, created on first use.
export const pdfEngine = (): Promise<Engine> =>
    (engine ??= themeFromCssFile('src/styles.css').then((theme) =>
        createEngine({ theme }),
    ))
```

`themeFromCssFile()` reads the CSS and its `@rentnerkev/*` imports at run time, relative to the working directory: right for `vite dev` and for servers started from the project directory. When only `.output` is deployed, read the CSS at build time instead; Vite inlines it into the server bundle:

```ts
import { createEngine, themeFromCss } from '@rentnerkev/pdf'
import appCss from '../styles.css?raw'

engine ??= createEngine({
    theme: themeFromCss(appCss, { source: 'src/styles.css' }),
})
```

`themeFromCss()` does not follow `@import`s (it lists them in `engine.themeWarnings`), so keep the tokens the PDFs use in that file.

## The document

`src/pdf/invoice.tsx`, a React component like any other: hooks, context and `use()` work.

```tsx
import type { TableColumn } from '@rentnerkev/pdf'
import {
    Document,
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
import logo from './logo.svg?raw'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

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
                footer={
                    <Text className="text-right text-[7pt] text-gray-600">
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                }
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
                    runningTotals={{
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                    }}
                    totals={{ label: 'Nettobetrag' }}
                />
            </Page>
        </Document>
    )
}
```

`Invoice`, `InvoiceItem` and `loadInvoice()` are the app's own types and data access. The fixture's [`invoice.tsx`](../../.github/fixtures/tanstack-start/src/pdf/invoice.tsx) is the complete, tested version (address field, VAT, totals, context).

## Server route

`src/server/invoice-pdf.ts` renders the document into a response:

```ts
import { renderToPdf } from '@rentnerkev/pdf/react'
import { createElement } from 'react'
import { InvoiceDocument } from '../pdf/invoice.tsx'
import { pdfEngine } from './pdf-engine.ts'

export async function invoicePdfResponse(number: string): Promise<Response> {
    const pdf = await renderToPdf(
        createElement(InvoiceDocument, { invoice: loadInvoice(number) }),
        { engine: await pdfEngine(), timeoutMs: 10_000 },
    )
    return new Response(pdf, {
        headers: {
            'content-type': 'application/pdf',
            'content-disposition': `inline; filename="${number}.pdf"`,
        },
    })
}
```

`src/routes/api/invoices/$number.ts` answers `GET /api/invoices/RE-2026-0042`:

```ts
import { createFileRoute } from '@tanstack/react-router'
import { invoicePdfResponse } from '../../../server/invoice-pdf.ts'

export const Route = createFileRoute('/api/invoices/$number')({
    server: {
        handlers: {
            GET: ({ params }) => invoicePdfResponse(params.number),
        },
    },
})
```

## Server function

The same response from a server function the page calls (`createServerFn` handlers may return a `Response`):

```ts
import { createServerFn } from '@tanstack/react-start'
import { invoicePdfResponse } from '../server/invoice-pdf.ts'

export const getInvoicePdf = createServerFn({ method: 'GET' })
    .validator((number: string) => number)
    .handler(({ data }) => invoicePdfResponse(data))
```

## Deployment

- Run `vite build` with the preset you deploy (`node-server`, `bun`, or `NITRO_PRESET=…`) on the deployment platform. `NITRO_PRESET` applies only when the config sets no `preset`.
- RentnerPDF's loader names all six bundled `.node` binaries, so Nitro's file tracing copies every one of them into `.output/server/node_modules`. For a single-target deployment, leave out the other five with the tracer's `ignore` option. The output keeps the deployment's binary, the fonts and the WebAssembly fallback; CI checks this with the `node-server` output on Linux and Windows. The binding names are listed in the [Next.js recipe](nextjs.md#smaller-serverless-output).

    ```ts
    // Deploys to linux-x64-gnu: drop the other native bindings.
    const otherBindings =
        /@rentnerkev[\\/]pdf[\\/]dist[\\/]native[\\/]rentnerpdf\.(?!linux-x64-gnu\.node$)[\w-]+\.node$/

    nitro({
        traceOpts: { nft: { ignore: (path) => otherBindings.test(path) } },
    })
    ```

    If the kept binary does not match the server, the default `backend: 'auto'` falls back to the slower WebAssembly engine with a console warning.

- Run each output with its own runtime: `node-server` with Node.js, `bun` with Bun. The plugin keeps `react-dom` external, and Bun resolves `react-dom/server` to `server.bun.js`, which the `node-server` output does not contain (`Cannot find package 'react-dom'`).
- Cloudflare and other edge presets are not supported yet (see [Cloudflare Workers](cloudflare-workers.md)).
- Run the server with `NODE_ENV=production`: React's development build renders several times slower.
