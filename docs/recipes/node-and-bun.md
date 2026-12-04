# Node.js, Bun and Deno services

Services without React use the own JSX runtime: no React, no build plugin, no configuration besides the JSX setting. Verified locally on Windows with Node.js 25 and Bun 1.4.5: `node:http`, Express 5.3, Fastify 5.12 and Hono 4.13 on Node.js, and `Bun.serve`, all five returning byte-identical PDFs.

## Install

```sh
bun add @rentnerkev/pdf
```

## The document

`src/pdf/invoice.tsx`, written once for every server below:

```tsx
import {
    Document,
    Page,
    PageNumber,
    Table,
    Text,
    TotalPages,
    type TableColumn,
} from '@rentnerkev/pdf'

interface Item {
    readonly description: string
    readonly cents: number
}

const columns = [
    { key: 'description', header: 'Beschreibung', width: '1fr' },
    {
        key: 'cents',
        header: 'Betrag',
        width: '30mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Item>[]

// Components may be async and load their data.
export async function Invoice({ number }: { number: string }) {
    const items: Item[] = await loadItems(number)
    return (
        <Document title={`Rechnung ${number}`} lang="de-DE">
            <Page
                size="A4"
                className="p-[20mm] text-[10pt]"
                footer={
                    <Text className="text-right text-[8pt]">
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className="mb-4 text-xl font-bold">
                    Rechnung {number}
                </Text>
                <Table
                    data={items}
                    columns={columns}
                    rowClassName="odd:bg-gray-50"
                    totals={{ label: 'Summe' }}
                />
            </Page>
        </Document>
    )
}
```

`src/pdf/engine.ts`, one engine per process:

```ts
import { createEngine } from '@rentnerkev/pdf'

export const engine = await createEngine()
```

## Node.js

Node.js runs `.ts` files but not JSX, so compile the service with `tsc` (or run it with a TypeScript loader). `tsconfig.json`:

```json
{
    "compilerOptions": {
        "target": "ES2023",
        "module": "nodenext",
        "jsx": "react-jsx",
        "jsxImportSource": "@rentnerkev/pdf",
        "rewriteRelativeImportExtensions": true,
        "rootDir": "src",
        "outDir": "dist",
        "strict": true
    },
    "include": ["src"]
}
```

`node:http` (`src/server.tsx`, then `tsc && node dist/server.js`):

```tsx
import { createServer } from 'node:http'
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

createServer(async (request, response) => {
    if (request.url !== '/invoice.pdf') return response.writeHead(404).end()
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    response
        .writeHead(200, {
            'content-type': 'application/pdf',
            'content-length': pdf.byteLength,
        })
        .end(pdf)
}).listen(3000)
```

The route handler of the other frameworks:

```tsx
// Express 5
app.get('/invoice.pdf', async (_request, response) => {
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    response.type('application/pdf').send(pdf)
})

// Fastify 5
app.get('/invoice.pdf', async (_request, reply) => {
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    return reply.type('application/pdf').send(pdf)
})

// Hono (with @hono/node-server on Node.js; on Bun, export the app)
app.get('/invoice.pdf', async (c) => {
    const pdf = await engine.render(<Invoice number="RE-2026-0042" />)
    return c.body(pdf, 200, { 'content-type': 'application/pdf' })
})
```

**The pitfall:** forgetting `jsxImportSource`. Without it, the JSX compiles to React's runtime (`react/jsx-runtime`) instead of RentnerPDF's. Set it in the tsconfig of the service (or of a `pdf/` folder) or per file with `/** @jsxImportSource @rentnerkev/pdf */`. Without JSX, the factories (`document()`, `page()`, `table()`, …) build the same documents and run as plain `.ts` (`node server.ts`).

## Bun

Bun runs the `.tsx` files directly with the same JSX settings from the project's `tsconfig.json` (or the per-file pragma), no build step:

```tsx
import { engine } from './pdf/engine.ts'
import { Invoice } from './pdf/invoice.tsx'

Bun.serve({
    port: 3000,
    routes: {
        '/invoice.pdf': async () =>
            new Response(
                await engine.render(<Invoice number="RE-2026-0042" />),
                {
                    headers: { 'content-type': 'application/pdf' },
                },
            ),
    },
})
```

**The pitfall:** the same `jsxImportSource` setting as on Node.js. Deploy the service with its `node_modules` (or in a container image built on the target platform): the engine loads its native addon and the bundled fonts from the installed package.

## Deno

Deno 2.9+ runs the package from the project's `node_modules`, installed with npm, pnpm, Yarn or Bun. The engine reads its fonts and engine files and the environment; the native addon also needs FFI:

```sh
deno run --allow-read --allow-env --allow-ffi --allow-net server.ts
```

Without `--allow-ffi`, create the engine with `backend: 'wasm'`. CI runs the native and the WebAssembly smoke test as plain ES modules on Linux x64 (Deno 2.9.8). Deno's `npm:` imports without a `node_modules` directory and Deno's own JSX settings are not tested.

## With React

Projects that already use React on the server can write the same document with `@rentnerkev/pdf/react` and render it with `renderToPdf(<Invoice />, { engine })` ([React in the usage guide](../usage.md#react)); keep the project's React JSX setup.
