// The Rust reader of invoice XML in its own WebAssembly module, loaded once
// per JavaScript realm and module. It knows neither the native addon nor the
// package's own module URL, so the viewer's worker can bundle it and read
// with the copy next to its script.
import { readFileUrl } from '../engine/asset-base.ts'
import type {
    InvoiceWasmExports,
    XmlInvoiceReader,
    XmlInvoiceReadLimits,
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

/** Readers by the URL of their module, or by `bundledKey`. */
const loaded = new Map<string, Promise<XmlInvoiceReader>>()
const bundledKey = 'bundled'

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

/** The module to instantiate: a compiled one or the one at a URL. */
async function load(
    source: URL | object,
    key: string,
): Promise<XmlInvoiceReader> {
    const exports =
        source instanceof URL
            ? (await WebAssembly.instantiate(await wasmBytes(source))).instance
                  .exports
            : (await WebAssembly.instantiate(source)).exports
    const reader = wasmReader(exports as InvoiceWasmExports)
    return (...args) => {
        try {
            return reader(...args)
        } catch (error) {
            // A trapped instance may hold broken state: load a new one.
            loaded.delete(key)
            throw error
        }
    }
}

/**
 * The reader of the WebAssembly module at `source`, or of the compiled
 * module, loaded on first use. A failed load is tried again.
 */
export function invoiceWasmReader(
    source: URL | object,
): Promise<XmlInvoiceReader> {
    const key = source instanceof URL ? source.href : bundledKey
    let reader = loaded.get(key)
    if (reader === undefined) {
        reader = load(source, key).catch((error: unknown) => {
            loaded.delete(key)
            throw error
        })
        loaded.set(key, reader)
    }
    return reader
}

/** What `read` makes of `xml` within `limits`. */
export const readWithin = (
    read: XmlInvoiceReader,
    xml: Uint8Array | string,
    limits: XmlInvoiceReadLimits,
): string =>
    read(
        xml,
        typeof xml === 'string',
        limits.maxInputBytes,
        limits.maxDepth,
        limits.maxElements,
        limits.maxAttributes,
    )
