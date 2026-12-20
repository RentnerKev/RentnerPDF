// Loads the Rust reader of invoice XML on first use, once per JavaScript
// realm and module URL: the WebAssembly module that a Worker bundles, the
// native addon in Node.js and Bun, or else `rentnerpdf_invoice.wasm`.
import type { XmlInvoiceReader } from './Types/xml-invoice-reader.ts'
import { invoiceWasmReader } from './wasm-invoice-reader.ts'

let bundledModule: object | undefined
let native: Promise<XmlInvoiceReader | undefined> | undefined

/**
 * Uses the compiled `rentnerpdf_invoice.wasm` that a Cloudflare Worker
 * bundles (the `workerd` entry) instead of loading one from a file or URL.
 * Bun imports the file as its path, which the reader loads by itself.
 */
export function useBundledInvoiceWasm(module: unknown): void {
    if (typeof module === 'object' && module !== null) bundledModule = module
}

/**
 * The module in the package's `wasm/pkg/`. The literal URL keeps it visible
 * to server file tracers; `@vite-ignore` keeps bundlers from copying it into
 * client output (browsers use `assetBaseUrl`, the viewer its own copy).
 */
const packagedWasmUrl = (): URL =>
    new URL(
        /* @vite-ignore */ '../wasm/pkg/rentnerpdf_invoice.wasm',
        import.meta.url,
    )

/**
 * The reader of the native addon, in Node.js and Bun with the platform
 * package installed. The loader's URL is computed, so client bundles leave
 * it and the addon out.
 */
async function loadNative(): Promise<XmlInvoiceReader | undefined> {
    if (typeof globalThis.process?.getBuiltinModule !== 'function')
        return undefined
    const loader = '../native/loader.js'
    try {
        const { nativeBinding } = (await import(
            /* @vite-ignore */ /* turbopackIgnore: true */ /* webpackIgnore: true */
            new URL(loader, import.meta.url).href
        )) as typeof import('../native/loader.ts')
        const reader = nativeBinding().readXmlInvoice as
            XmlInvoiceReader | undefined
        return typeof reader === 'function' ? reader : undefined
    } catch {
        // Without the addon, the WebAssembly module reads the same way.
        return undefined
    }
}

/**
 * The reader, loaded on first use: the bundled module, or else the native
 * addon or the module at `url`, by default the package's own. A failed load
 * is tried again.
 */
export async function xmlInvoiceReader(url?: URL): Promise<XmlInvoiceReader> {
    // The package's URL only when needed: a Worker may have no module URL.
    const source = bundledModule ?? url ?? packagedWasmUrl()
    if (source instanceof URL) {
        native ??= loadNative()
        const reader = await native
        if (reader !== undefined) return reader
    }
    return invoiceWasmReader(source)
}
