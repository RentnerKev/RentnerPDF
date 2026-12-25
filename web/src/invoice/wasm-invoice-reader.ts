// The Rust reader of invoice XML in its own WebAssembly module, loaded once
// per JavaScript realm and module. It knows neither the native addon nor the
// package's own module URL, so the viewer's worker can bundle it and read
// with the copy next to its script.
import { readFileUrl } from '../engine/asset-base.ts'
import type {
    InvoiceWasmExports,
    XmlInvoiceEngine,
    XmlInvoiceReader,
    XmlInvoiceReadLimits,
} from './Types/xml-invoice-reader.types.ts'

const abiVersion = 2

interface WasmInstance {
    readonly exports: unknown
}

declare const WebAssembly: {
    instantiate(
        bytes: ArrayBuffer | Uint8Array,
    ): Promise<{ readonly instance: WasmInstance }>
    instantiate(module: object): Promise<WasmInstance>
    readonly Module: new (bytes: ArrayBuffer | Uint8Array) => object
    readonly Instance: new (module: object) => WasmInstance
}

const encoder = new TextEncoder()
const decoder = new TextDecoder()

/** Engines by the URL of their module, or by `bundledKey`. */
const loaded = new Map<string, Promise<XmlInvoiceEngine>>()
const bundledKey = 'bundled'
/**
 * What each instance and its engine threw, once one did: a trapped
 * instance may hold broken state.
 */
const trapped = new WeakMap<object, unknown>()

/** Whether `engine` threw once, so that no caller may use it again. */
export function hasTrapped(engine: XmlInvoiceEngine): boolean {
    return trapped.has(engine)
}

async function wasmBytes(url: URL): Promise<ArrayBuffer | Uint8Array> {
    if (url.protocol === 'file:') return readFileUrl(url, 'the invoice reader')
    const response = await fetch(url)
    if (!response.ok)
        throw new Error(
            `Cannot load the RentnerPDF invoice reader from ${url.href}: HTTP ${response.status}`,
        )
    return response.arrayBuffer()
}

/**
 * A function of the module: `run` reads or validates its input. Whatever it
 * throws goes to `trap` first. After that, the instance does not run again:
 * a caller that took the engine before gets the same error.
 */
function wasmFunction(
    wasm: InvoiceWasmExports,
    run: InvoiceWasmExports['rpdf_invoice_read'],
    trap: (error: unknown) => void,
): XmlInvoiceReader {
    return (xml, text, maxInputBytes, maxDepth, maxElements, maxAttributes) => {
        if (trapped.has(wasm)) throw trapped.get(wasm)
        try {
            const bytes = typeof xml === 'string' ? encoder.encode(xml) : xml
            const pointer = wasm.rpdf_invoice_input(bytes.byteLength) >>> 0
            if (pointer === 0)
                throw new RangeError(
                    'The RentnerPDF invoice reader has no memory for the XML',
                )
            if (bytes.byteLength > 0)
                new Uint8Array(
                    wasm.memory.buffer,
                    pointer,
                    bytes.byteLength,
                ).set(bytes)
            const status = run(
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
        } catch (error) {
            trap(error)
            throw error
        }
    }
}

/**
 * The functions of the instance. Once one throws, the engine counts as
 * trapped and `forget` drops it.
 */
function wasmEngine(
    wasm: InvoiceWasmExports,
    forget?: () => void,
): XmlInvoiceEngine {
    if (wasm.rpdf_invoice_abi_version() !== abiVersion)
        throw new Error('Incompatible RentnerPDF invoice WebAssembly interface')
    function trap(error: unknown) {
        trapped.set(wasm, error).set(engine, error)
        forget?.()
    }
    const engine: XmlInvoiceEngine = {
        read: wasmFunction(wasm, wasm.rpdf_invoice_read, trap),
        validate: wasmFunction(wasm, wasm.rpdf_invoice_validate, trap),
    }
    return engine
}

/** The module to instantiate: a compiled one or the one at a URL. */
async function load(
    source: URL | object,
    forget: () => void,
): Promise<XmlInvoiceEngine> {
    const exports =
        source instanceof URL
            ? (await WebAssembly.instantiate(await wasmBytes(source))).instance
                  .exports
            : (await WebAssembly.instantiate(source)).exports
    return wasmEngine(exports as InvoiceWasmExports, forget)
}

/**
 * The module instantiated at once: a compiled one, or one in a file that
 * the runtime reads through `process.getBuiltinModule('fs')`. Undefined
 * for a module at an HTTP URL, which only loads asynchronously.
 */
function instantiateSync(source: URL | object): unknown {
    if (!(source instanceof URL))
        return new WebAssembly.Instance(source).exports
    const files = globalThis.process?.getBuiltinModule?.('fs')
    if (source.protocol !== 'file:' || files === undefined) return undefined
    return new WebAssembly.Instance(
        new WebAssembly.Module(files.readFileSync(source)),
    ).exports
}

/**
 * The reader and validation of the WebAssembly module at `source`, or of
 * the compiled module, loaded on first use. A failed load is tried again,
 * and a trapped engine is loaded anew.
 */
export function invoiceWasmEngine(
    source: URL | object,
): Promise<XmlInvoiceEngine> {
    const key = source instanceof URL ? source.href : bundledKey
    // When the load fails or the engine traps. Neither happens twice, as a
    // trapped engine refuses to run, so a newer engine under the key stays.
    function forget() {
        loaded.delete(key)
    }
    let engine = loaded.get(key)
    if (!engine) {
        engine = load(source, forget)
        engine.catch(forget)
        loaded.set(key, engine)
    }
    return engine
}

/**
 * An engine of the module at `source` or of the compiled module,
 * instantiated at once where the runtime can (see `instantiateSync`). It
 * has its own instance, which `hasTrapped` reports after a trap.
 */
export function invoiceWasmEngineSync(
    source: URL | object,
): XmlInvoiceEngine | undefined {
    const exports = instantiateSync(source)
    return exports === undefined
        ? undefined
        : wasmEngine(exports as InvoiceWasmExports)
}

/** The reader of the WebAssembly module at `source`, as `invoiceWasmEngine`. */
export async function invoiceWasmReader(
    source: URL | object,
): Promise<XmlInvoiceReader> {
    return (await invoiceWasmEngine(source)).read
}

/** What `read` makes of `xml` within `limits`. */
export function readWithin(
    read: XmlInvoiceReader,
    xml: Uint8Array | string,
    limits: XmlInvoiceReadLimits,
): string {
    return read(
        xml,
        typeof xml === 'string',
        limits.maxInputBytes,
        limits.maxDepth,
        limits.maxElements,
        limits.maxAttributes,
    )
}
