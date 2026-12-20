// Loads the Rust reader of invoice XML on first use, once per JavaScript
// realm and module URL: the WebAssembly module that a Worker bundles, the
// native addon in Node.js and Bun, or else `rentnerpdf_invoice.wasm`.
import { readFileUrl } from '../engine/asset-base.ts'
import type {
    InvoiceWasmExports,
    XmlInvoiceReader,
} from './Types/xml-invoice-reader.ts'

const abiVersion = 1

interface WasmInstance {
    readonly exports: unknown
}

declare const WebAssembly: {
    instantiate(
        bytes: ArrayBuffer | Uint8Array,
    ): Promise<{ readonly instance: WasmInstance }>
    instantiate(module: object): Promise<WasmInstance>
}

const encoder = new TextEncoder()
const decoder = new TextDecoder()

let bundledModule: object | undefined
let native: Promise<XmlInvoiceReader | undefined> | undefined
const loaded = new Map<string, Promise<XmlInvoiceReader>>()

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

async function wasmBytes(url: URL): Promise<ArrayBuffer | Uint8Array> {
    if (url.protocol === 'file:') return readFileUrl(url, 'the invoice reader')
    const response = await fetch(url)
    if (!response.ok)
        throw new Error(
            `Cannot load the RentnerPDF invoice reader from ${url.href}: HTTP ${response.status}`,
        )
    return response.arrayBuffer()
}

function wasmReader(wasm: InvoiceWasmExports): XmlInvoiceReader {
    if (wasm.rpdf_invoice_abi_version() !== abiVersion)
        throw new Error('Incompatible RentnerPDF invoice WebAssembly interface')
    return (xml, text, maxInputBytes, maxDepth, maxElements, maxAttributes) => {
        const bytes = typeof xml === 'string' ? encoder.encode(xml) : xml
        const pointer = wasm.rpdf_invoice_input(bytes.byteLength) >>> 0
        if (pointer === 0)
            throw new RangeError(
                'The RentnerPDF invoice reader has no memory for the XML',
            )
        if (bytes.byteLength > 0)
            new Uint8Array(wasm.memory.buffer, pointer, bytes.byteLength).set(
                bytes,
            )
        const status = wasm.rpdf_invoice_read(
            text ? 1 : 0,
            maxInputBytes,
            maxDepth,
            maxElements,
            maxAttributes,
        )
        if (status !== 0)
            throw new Error(`Unexpected invoice reader status ${status}`)
        try {
            return decoder.decode(
                new Uint8Array(
                    wasm.memory.buffer,
                    wasm.rpdf_invoice_output_ptr() >>> 0,
                    wasm.rpdf_invoice_output_len() >>> 0,
                ),
            )
        } finally {
            wasm.rpdf_invoice_release()
        }
    }
}

async function loadWasm(url: URL): Promise<XmlInvoiceReader> {
    const exports =
        bundledModule === undefined
            ? (await WebAssembly.instantiate(await wasmBytes(url))).instance
                  .exports
            : (await WebAssembly.instantiate(bundledModule)).exports
    return wasmReader(exports as InvoiceWasmExports)
}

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

async function load(url: URL): Promise<XmlInvoiceReader> {
    if (bundledModule === undefined) {
        native ??= loadNative()
        const reader = await native
        if (reader !== undefined) return reader
    }
    const reader = await loadWasm(url)
    return (...args) => {
        try {
            return reader(...args)
        } catch (error) {
            // A trapped instance may hold broken state: load a new one.
            loaded.delete(url.href)
            throw error
        }
    }
}

/**
 * The reader, loaded on first use with the module at `url`, by default the
 * package's own; a failed load is tried again.
 */
export function xmlInvoiceReader(
    url: URL = packagedWasmUrl(),
): Promise<XmlInvoiceReader> {
    let reader = loaded.get(url.href)
    if (reader === undefined) {
        reader = load(url).catch((error: unknown) => {
            loaded.delete(url.href)
            throw error
        })
        loaded.set(url.href, reader)
    }
    return reader
}
