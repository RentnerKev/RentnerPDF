# Cloudflare Workers

Verified with Wrangler 4.177.0 and its workerd: in CI on Linux with the fixture in [`tests/e2e/fixtures/cloudflare-workers`](../../tests/e2e/fixtures/cloudflare-workers). `wrangler deploy --dry-run` bundles the fixture's Worker, which sets up its fonts like the one below, and `wrangler dev` renders its two-page invoice in local workerd. The Worker was not deployed to Cloudflare from CI.

## How it works

Wrangler resolves `@rentnerkev/pdf` through the `workerd` export condition. That entry has the same API as the root entry, but its `createEngine()` uses the WebAssembly engine bundled into the Worker: the glue as code, the `.wasm` file as a compiled module. A Worker has no file system, so it cannot read the bundled Noto Sans files. Import the fonts you need as Data modules and pass them to [`configurePdf()`](../usage.md#one-setup-for-all-renders) with `defaultFont: false`. Without that, `render()`, `pdfResponse()` and the other functions that render a document reject with a `TypeError` that says so. `openInvoice()`, `getInvoiceFile()`, `exportPages()` and `mergePdfs()` work as they are: they read and write existing PDFs, which needs no fonts. Only `toPdf()` of an opened invoice renders and needs them.

## Install and configuration

```sh
bun add @rentnerkev/pdf
bun add -d wrangler
```

Add these options to the Worker's `tsconfig.json`.

```json
{
    "compilerOptions": {
        "target": "ES2023",
        "lib": ["ES2023", "DOM"],
        "module": "ESNext",
        "moduleResolution": "bundler",
        "jsx": "react-jsx",
        "jsxImportSource": "@rentnerkev/pdf",
        "strict": true,
        "noEmit": true,
        "skipLibCheck": true
    },
    "include": ["src"]
}
```

Set the entry file and TypeScript configuration in `wrangler.toml`.

```toml
name = "pdf-worker"
main = "src/index.tsx"
compatibility_date = "2026-11-01"
tsconfig = "tsconfig.json"

[[rules]]
type = "Data"
globs = ["**/*.ttf", "**/*.woff2"]
fallthrough = true
```

The rule makes Wrangler import `.ttf` and `.woff2` files as `ArrayBuffer`s. Wrangler's own rules already take `.wasm` files as compiled modules. The Worker needs no `nodejs_compat` flag. For TypeScript, declare the font imports (`src/fonts.d.ts`):

<!-- snippet: web/src/tests/docs/recipes/cloudflare-workers/fonts.d.ts#fonts -->

```ts
declare module '*.ttf' {
    const bytes: ArrayBuffer
    export default bytes
}

declare module '*.woff2' {
    const bytes: ArrayBuffer
    export default bytes
}
```

## Worker

`src/index.tsx`:

<!-- snippet: web/src/tests/docs/recipes/cloudflare-workers/index.tsx#worker -->

```tsx
import {
    configurePdf,
    Document,
    Page,
    pdfResponse,
    Text,
} from '@rentnerkev/pdf'
import bold from '@rentnerkev/pdf/fonts/NotoSans-Bold.ttf'
import regular from '@rentnerkev/pdf/fonts/NotoSans-Regular.ttf'

// The first render starts one engine per isolate, which all requests share.
configurePdf({ defaultFont: false, fonts: [regular, bold] })

function Invoice({ number }: { number: string }) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-[20mm]">
                <Text className="text-xl font-bold">Invoice {number}</Text>
            </Page>
        </Document>
    )
}

export default {
    fetch(request: Request): Promise<Response> {
        return pdfResponse(request, <Invoice number="RE-1001" />, {
            filename: 'RE-1001.pdf',
        })
    },
}
```

`fonts` takes these bytes or an `https:` URL here. A path such as `'fonts/Brand.ttf'` fails, because there is no such file in a Worker. If the pages of your app also render, name their fonts in `browser: { fonts: ['/fonts/Brand.woff2'] }`.

The package exports the four bundled fonts as `@rentnerkev/pdf/fonts/NotoSans-{Regular,Bold,Italic,BoldItalic}.ttf`; import only the styles your documents use. Your own TrueType, OpenType, WOFF2 or WOFF files work the same way; WOFF2 files are the smallest. Without `defaultFont: false`, the first render fails with a `TypeError` that says so. An `assetBaseUrl` whose `fonts/` directory serves the four files also works, because the engine then fetches them; CI does not cover that variant.

## Size and plan limits

The WebAssembly engine takes about 2.9 MB compressed. With the regular and bold font, the fixture uploads about 8.3 MB, 3.3 MB compressed. That is above the Workers Free plan's limit of 3 MB and within the Workers Paid plan's 10 MB ([Cloudflare's limits](https://developers.cloudflare.com/workers/platform/limits/#worker-size)). Plan for Workers Paid. The CI job prints the size of each run and fails above 10 MB.

The engine renders on the request's thread. Large documents count against the Worker's CPU time limit; measure your documents with `wrangler dev` before deploying.

## Not covered

- Nitro's `cloudflare-*` presets (TanStack Start), Next.js' edge runtime and other edge runtimes: untested. They may bundle the `workerd` entry, but each bundler has its own rules for `.wasm` and font imports. Render PDFs in a Node.js or Bun service ([recipe](node-and-bun.md)) and call it from there, or in a plain Worker as above.
- `backend: 'native'`: Workers cannot load native addons, so it fails; the default `'auto'` and `'wasm'` use the bundled WebAssembly engine.
- React documents (`@rentnerkev/pdf/react`) in a Worker: untested. Use the own JSX runtime as above.
