# Next.js

Verified with Next.js 16.5.0 (Turbopack) and React 19.3.1: in CI on Linux with the fixture in [`.github/fixtures/nextjs`](../../.github/fixtures/nextjs). `next build` with `output: 'standalone'`, the standalone server run away from the project, and the App Router route and the Pages Router API route below rendering on the native and the WebAssembly engine, with all native bindings and with only the host's. `next dev` was checked locally on Windows with Next.js 16.4.6.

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

Keep `@rentnerkev/pdf` external so Next.js loads the native binary from the installed package at runtime. Next.js' file tracing then copies what the package needs into `output: 'standalone'` and serverless functions: its code, the fonts, the WebAssembly engine and the native bindings.

## Smaller serverless output

The loader names all six native bindings, so the traced output carries every one of them: the package takes about 60 MB of a standalone build. When the deployment target is known, leave out the other five; the package then takes about 19 MB. The output keeps the target's binding, the fonts and the WebAssembly engine as fallback:

```ts
const config: NextConfig = {
    serverExternalPackages: ['@rentnerkev/pdf'],
    // Deploys to linux-x64-gnu (Vercel, most Linux servers with glibc).
    outputFileTracingExcludes: {
        '/*': [
            '**/@rentnerkev/pdf/dist/native/rentnerpdf.{win32-x64-msvc,win32-arm64-msvc,linux-x64-musl,linux-arm64-gnu,linux-arm64-musl}.node',
        ],
    },
}
```

| Deployment                          | Keep the binding                      |
| ----------------------------------- | ------------------------------------- |
| Linux x64 with glibc (Vercel, AWS)  | `linux-x64-gnu`                       |
| Linux x64 with musl (Alpine images) | `linux-x64-musl`                      |
| Linux arm64 with glibc (Graviton)   | `linux-arm64-gnu`                     |
| Linux arm64 with musl               | `linux-arm64-musl`                    |
| Windows x64 / arm64                 | `win32-x64-msvc` / `win32-arm64-msvc` |
| macOS                               | none: the WebAssembly engine renders  |

Turbopack, the default bundler of `next build`, matches `{a,b}` alternatives but no `!(…)` patterns, so list the five bindings to drop. The excludes depend on the deployment, not on the build machine. If the kept binding does not match the server, the default `backend: 'auto'` falls back to the WebAssembly engine with a console warning. That engine renders on the calling thread and is slower; `backend: 'native'` fails instead.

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
