# Next.js

CI uses Next.js 16.5.0 (Turbopack) and React 19.3.1 in the [Next.js fixture](../../.github/fixtures/nextjs). It runs the standalone server away from the project and renders an App Router route and a Pages Router API route on the native and WebAssembly engines. `next dev` was checked locally on Windows with Next.js 16.4.6.

## Install and configuration

```sh
bun add @rentnerkev/pdf
```

`next.config.ts`:

```ts
import type { NextConfig } from 'next'

const config: NextConfig = {
    serverExternalPackages: ['@rentnerkev/pdf'],
}

export default config
```

Keep `@rentnerkev/pdf` external so Next.js loads the native binary from the installed platform package at runtime. File tracing copies the SDK, fonts, WebAssembly engine and the installed addon into standalone or serverless output.

## Deployment target

Install dependencies on the deployment target so the package manager selects the correct optional package. For example, a Linux x64 deployment using glibc installs `@rentnerkev/pdf-linux-x64-gnu`. If the addon is unavailable, `backend: 'auto'` falls back to the bundled WebAssembly engine and `backend: 'native'` reports the missing binding.

## App Router route handler

The route can build the PDF with RentnerPDF's factories using the app's existing TypeScript configuration. Save this example as `app/invoices/[number]/route.ts`.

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
