// Loads the Rust reader of invoice XML on first use, once per JavaScript
// realm and module URL: the WebAssembly module that a Worker bundles, the
// native addon in Node.js and Bun, or else `rentnerpdf_invoice.wasm`.
import type {
    XmlInvoiceEngine,
    XmlInvoiceReader,
} from './Types/xml-invoice-reader.types.ts'
import {
    hasTrapped,
    invoiceWasmEngine,
    invoiceWasmEngineSync,
} from './wasm-invoice-reader.ts'

let bundledModule: object | undefined
let native: Promise<XmlInvoiceEngine | undefined> | undefined
/** The engine loaded last in this realm, for synchronous callers. */
let ready: XmlInvoiceEngine | undefined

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
function packagedWasmUrl(): URL {
    return new URL(
        /* @vite-ignore */ '../wasm/pkg/rentnerpdf_invoice.wasm',
        import.meta.url,
    )
}

/** The native loader, next to this module in the package. */
const nativeLoader = '../native/loader.js'

type NativeLoader = typeof import('../native/loader.ts')

/** The reader and validation of the addon, if it has both. */
function nativeEngine({
    nativeBinding,
}: NativeLoader): XmlInvoiceEngine | undefined {
    const binding = nativeBinding()
    const read = binding.readXmlInvoice as XmlInvoiceReader | undefined
    const validate = binding.validateXmlInvoice as XmlInvoiceReader | undefined
    return typeof read === 'function' && typeof validate === 'function'
        ? { read, validate }
        : undefined
}

/**
 * The reader and validation of the native addon, in Node.js and Bun with
 * the platform package installed. The loader's URL is computed, so client
 * bundles leave it and the addon out.
 */
async function loadNative(): Promise<XmlInvoiceEngine | undefined> {
    if (typeof globalThis.process?.getBuiltinModule !== 'function')
        return undefined
    try {
        return nativeEngine(
            (await import(
                /* @vite-ignore */ /* turbopackIgnore: true */ /* webpackIgnore: true */
                new URL(nativeLoader, import.meta.url).href
            )) as NativeLoader,
        )
    } catch {
        // Without the addon, the WebAssembly module reads the same way.
        return undefined
    }
}

/**
 * `loadNative()` at once: Node.js and Bun require the ES module of the
 * loader synchronously. The require function is made at runtime, so
 * bundlers do not follow it.
 */
function loadNativeSync(): XmlInvoiceEngine | undefined {
    const modules = globalThis.process?.getBuiltinModule?.('module')
    if (modules === undefined) return undefined
    let engine: XmlInvoiceEngine | undefined
    try {
        const load = modules.createRequire(import.meta.url)
        engine = nativeEngine(load(nativeLoader) as NativeLoader)
    } catch {
        return undefined
    }
    if (engine !== undefined) native ??= Promise.resolve(engine)
    return engine
}

/**
 * The reader and validation, loaded on first use: the bundled module, or
 * else the native addon or the module at `url`, by default the package's
 * own. A failed load is tried again.
 */
export async function xmlInvoiceEngine(url?: URL): Promise<XmlInvoiceEngine> {
    // The package's URL only when needed: a Worker may have no module URL.
    const source = bundledModule ?? url ?? packagedWasmUrl()
    if (source instanceof URL) {
        native ??= loadNative()
        const engine = await native
        if (engine !== undefined) return (ready = engine)
    }
    return (ready = await invoiceWasmEngine(source))
}

/**
 * The engine loaded last in this realm, without loading one. One that
 * trapped since, on any path, is not given again: a trapped WebAssembly
 * instance may hold broken state.
 */
export function readyXmlInvoiceEngine(): XmlInvoiceEngine | undefined {
    if (ready && hasTrapped(ready)) ready = undefined
    return ready
}

/**
 * The engine at once, for synchronous callers: the one loaded last in this
 * realm, or else one that loads synchronously like `xmlInvoiceEngine()`:
 * the module a Worker bundles, the native addon, or the package's own
 * module from its file. Undefined where none can, as in a browser before
 * the module has loaded.
 */
export function xmlInvoiceEngineSync(): XmlInvoiceEngine | undefined {
    ready =
        readyXmlInvoiceEngine() ??
        (bundledModule === undefined
            ? (loadNativeSync() ?? packagedWasmSync())
            : wasmSync(bundledModule))
    return ready
}

/** `invoiceWasmEngineSync(source)`, or undefined if it fails. */
function wasmSync(source: URL | object): XmlInvoiceEngine | undefined {
    try {
        return invoiceWasmEngineSync(source)
    } catch {
        // As when it cannot load at all: the caller keeps what it has.
        return undefined
    }
}

/** The package's own module from its file, instantiated at once. */
function packagedWasmSync(): XmlInvoiceEngine | undefined {
    let url: URL
    try {
        url = packagedWasmUrl()
    } catch {
        // A bundle without a module URL has no file of its own.
        return undefined
    }
    return wasmSync(url)
}

/** The reader of `xmlInvoiceEngine(url)`. */
export async function xmlInvoiceReader(url?: URL): Promise<XmlInvoiceReader> {
    return (await xmlInvoiceEngine(url)).read
}
