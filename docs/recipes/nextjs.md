# Next.js

Verified locally on Windows with Next.js 16.4.6 (Turbopack) and React 19.3.1: `next dev`, and `next build` with `output: 'standalone'` whose server ran away from the project. Not part of CI.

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

Without `serverExternalPackages`, Turbopack tries to bundle the engine and the build stops with `Module not found: Can't resolve '@rentnerkev/pdf-linux-x64-gnu'` and similar errors. With it, Next.js loads the package from `node_modules` at run time, and `output: 'standalone'` copies the package, its fonts and the installed platform binary into `.next/standalone`.

## App Router route handler

Route handlers run in the React Server Components layer, which uses Next.js' own React build. Use the own JSX runtime there (recommended): it brings its own `createContext`/`useContext`, and components may be `async`. `app/invoices/[number]/route.tsx`:

```tsx
/** @jsxImportSource @rentnerkev/pdf */
import {
    createEngine,
    Document,
    Page,
    PageNumber,
    Text,
    TotalPages,
    type Engine,
} from '@rentnerkev/pdf'

let engine: Promise<Engine> | undefined

async function Invoice({ number }: { number: string }) {
    const invoice = await loadInvoice(number)
    return (
        <Document title={`Rechnung ${number}`} lang="de-DE">
            <Page
                size="A4"
                className="p-[20mm]"
                footer={
                    <Text className="text-right text-[8pt]">
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                }
            >
                <Text className="text-xl font-bold">
                    Rechnung {invoice.number}
                </Text>
            </Page>
        </Document>
    )
}

export async function GET(
    _request: Request,
    { params }: { params: Promise<{ number: string }> },
): Promise<Response> {
    const { number } = await params
    engine ??= createEngine()
    const pdf = await (await engine).render(<Invoice number={number} />)
    return new Response(pdf, { headers: { 'content-type': 'application/pdf' } })
}
```

React components from `@rentnerkev/pdf/react` also render in a route handler with `renderToPdf()`, as long as they use no hooks or context.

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

**The pitfall:** React hooks in an App Router route handler. The build rejects `createContext` there ("only available in Client Components"), and `use()` or other hooks fail at render time with `TypeError: Cannot read properties of null (reading 'use')`: the route's components run on Next.js' server-components React, while `renderToPdf` renders with `react-dom/static` from `node_modules`. Use the own JSX runtime in route handlers, or move hook-based PDF components to a Pages Router API route.
