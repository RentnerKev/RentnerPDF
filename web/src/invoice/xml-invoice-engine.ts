// Calls the Rust reader of invoice XML for `readXmlInvoice()` and
// `validateXmlInvoice()`: the same limits, the same module and the same
// JSON conventions for both.
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { isPdfHead } from '../engine/xml-head.ts'
import type {
    XmlInvoiceJsonReader,
    XmlInvoiceReadLimits,
} from './Types/xml-invoice-reader.types.ts'
import type {
    XmlInvoiceLimits,
    XmlInvoiceReadOptions,
    XmlInvoiceSource,
} from './Types/xml-invoice.types.ts'
import { xmlInvoiceInput } from './xml-invoice-source.ts'

const defaultLimits: XmlInvoiceReadLimits = {
    maxInputBytes: 32 * 1024 * 1024,
    maxDepth: 64,
    maxElements: 1_000_000,
    maxAttributes: 1_000_000,
}

function limitsOf(limits: XmlInvoiceLimits = {}): XmlInvoiceReadLimits {
    function limit(name: keyof XmlInvoiceLimits): number {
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
export function withUndefined(node: unknown): void {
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
 * What the function that `load` gives makes of the XML: the parsed JSON,
 * absent values undefined. XML beyond `maxInputBytes` is unreadable before
 * it is copied to the reader. An aborted `signal` rejects once the reader
 * has loaded, before the XML is read.
 */
export async function runXmlInvoice(
    load: () => Promise<XmlInvoiceJsonReader>,
    xml: XmlInvoiceSource,
    options: XmlInvoiceReadOptions,
    signal?: AbortSignal,
): Promise<unknown> {
    const input = xmlInvoiceInput(xml)
    const limits = limitsOf(options.limits)
    const size = input.length
    if (size > limits.maxInputBytes)
        return {
            status: 'unreadable',
            reason: 'limit',
            message: `The XML is larger than ${limits.maxInputBytes} bytes`,
        }
    const run = await load()
    // Loading can take a while: skip the XML of a request given up meanwhile.
    signal?.throwIfAborted()
    const result = JSON.parse(await run(input, limits)) as {
        readonly status: string
        readonly reason?: string
    }
    // A PDF is the usual mistake, and "invalid UTF-8" says nothing about it.
    if (result.status === 'unreadable' && isPdfHead(input))
        return {
            status: result.status,
            reason: result.reason,
            message:
                'This is a PDF, not XML: open it with openInvoice(), or take the XML out with getInvoiceFile()',
        }
    withUndefined(result)
    return result
}
