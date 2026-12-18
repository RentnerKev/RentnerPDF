# Node.js, Bun and Deno services

Services can write PDF components using RentnerPDF's JSX runtime. Verified locally on Windows with Node.js 25 and Bun 1.4.5: `node:http`, Express 5.3, Fastify 5.12 and Hono 4.13 on Node.js, and `Bun.serve`, all five returning byte-identical PDFs.

## Install and configure JSX

```sh
bun add @rentnerkev/pdf
```

Add the configuration below to your project's `tsconfig.json`. Node.js uses it to compile TSX. Bun reads the same configuration when it runs TSX directly.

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

## The document

`src/pdf/invoice.tsx`, written once for every server below:

<!-- snippet: web/src/tests/docs/recipes/node-and-bun/pdf/invoice.tsx#invoice -->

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

<!-- snippet: web/src/tests/docs/recipes/node-and-bun/pdf/engine.ts#engine -->

```ts
import { createEngine } from '@rentnerkev/pdf'

export const engine = await createEngine()
```

## Node.js

Set `type` to `module` in `package.json` and install the development dependencies with `npm install -D typescript @types/node`. Compile the TSX with `npx tsc` before running the emitted JavaScript.

Save the `node:http` example as `src/server.tsx` and run `node dist/server.js` after compilation.

<!-- snippet: web/src/tests/docs/recipes/node-and-bun/node-server.tsx#server -->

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

<!-- snippet: web/src/tests/docs/recipes/node-and-bun/frameworks.tsx#handlers -->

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

The [factories](../usage.md#factories) build the same documents from plain TypeScript.

## Bun

Save this example as `src/server.tsx` and run `bun src/server.tsx`.

<!-- snippet: web/src/tests/docs/recipes/node-and-bun/bun-server.tsx#server -->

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

Install dependencies on the deployment target so the package manager selects its native addon.

## Deno

Deno 2.9+ runs the package from the project's `node_modules`, installed with npm, pnpm, Yarn or Bun. The engine reads its fonts and engine files and the environment; the native addon also needs FFI:

```sh
deno run --allow-read --allow-env --allow-ffi --allow-net server.ts
```

Without `--allow-ffi`, create the engine with `backend: 'wasm'`. CI runs the native and the WebAssembly smoke test as plain ES modules on Linux x64 (Deno 2.9.8). Deno's `npm:` imports without a `node_modules` directory and Deno's own JSX settings are not tested.

## With React

Projects that already use React on the server can write the same document with `@rentnerkev/pdf/react` and render it with `renderToPdf(<Invoice />, { engine })` ([React in the usage guide](../usage.md#react)); keep the project's React JSX setup.
