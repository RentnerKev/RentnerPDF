// Calls the Rust reader of invoice XML for `readXmlInvoice()` and
// `validateXmlInvoice()`: the same limits, the same module and the same
// JSON conventions for both.
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import type { XmlInvoiceEngine } from './Types/xml-invoice-reader.ts'
import type {
    XmlInvoiceLimits,
    XmlInvoiceReadOptions,
} from './Types/xml-invoice.ts'
import { xmlInvoiceReader } from './xml-invoice-reader.ts'

const defaultLimits: Required<XmlInvoiceLimits> = {
    maxInputBytes: 32 * 1024 * 1024,
    maxDepth: 64,
    maxElements: 1_000_000,
    maxAttributes: 1_000_000,
}

function limitsOf(limits: XmlInvoiceLimits = {}): Required<XmlInvoiceLimits> {
    const limit = (name: keyof XmlInvoiceLimits): number => {
        const value = limits[name] ?? defaultLimits[name]
        if (typeof value !== 'number' || !(value >= 0))
            throw new TypeError(`limits.${name} must be a number of at least 0`)
        return value
    }
    return {
        maxInputBytes: limit('maxInputBytes'),
        maxDepth: limit('maxDepth'),
        maxElements: limit('maxElements'),
        maxAttributes: limit('maxAttributes'),
    }
}

/**
 * The reader writes every field, an absent value as null; the model has
 * the field with the value undefined.
 */
function withUndefined(node: unknown): void {
    if (typeof node !== 'object' || node === null) return
    if (Array.isArray(node)) {
        for (const item of node) withUndefined(item)
        return
    }
    const fields = node as Record<string, unknown>
    for (const key of Object.keys(fields)) {
        if (fields[key] === null) fields[key] = undefined
        else withUndefined(fields[key])
    }
}

/**
 * The package's WebAssembly module under `options.assetBaseUrl`, or
 * undefined for the package's own.
 */
export function wasmUrlOf(options: XmlInvoiceReadOptions): URL | undefined {
    const base = resolveAssetBaseUrl(options.assetBaseUrl)
    return base === undefined
        ? undefined
        : assetUrl('wasm/pkg/rentnerpdf_invoice.wasm', base)
}

/**
 * What the reader's `operation` makes of the XML, with the WebAssembly
 * module at `wasm` or the package's own: the parsed JSON, absent values
 * undefined. XML beyond `maxInputBytes` is unreadable before it is copied
 * to the reader. An aborted `signal` rejects once the reader has loaded.
 */
export async function runXmlInvoice(
    operation: keyof XmlInvoiceEngine,
    wasm: URL | undefined,
    xml: string | Uint8Array,
    options: XmlInvoiceReadOptions,
    signal?: AbortSignal,
): Promise<unknown> {
    const limits = limitsOf(options.limits)
    const size = typeof xml === 'string' ? xml.length : xml.byteLength
    if (size > limits.maxInputBytes)
        return {
            status: 'unreadable',
            reason: 'limit',
            message: `The XML is larger than ${limits.maxInputBytes} bytes`,
        }
    const engine = await xmlInvoiceReader(wasm)
    // Loading can take a while: skip the XML of a request given up meanwhile.
    signal?.throwIfAborted()
    const result: unknown = JSON.parse(
        engine[operation](
            xml,
            typeof xml === 'string',
            limits.maxInputBytes,
            limits.maxDepth,
            limits.maxElements,
            limits.maxAttributes,
        ),
    )
    withUndefined(result)
    return result
}
