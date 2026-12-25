// What the viewer loads before it can show a page: its worker and the engine
// for PDFs. The documents and `preloadPdfViewer()` share this state, so a
// route can start both before the code of the viewer has arrived.
import { assetUrl } from '../engine/asset-base.ts'
import type { ViewerWorker } from './Types/protocol.types.ts'

declare const Worker: new (
    url: URL,
    options: { type: 'module' },
) => ViewerWorker
declare const WebAssembly: { Module: new (bytes: Uint8Array) => object }

// Bound the cache to one module per kind. Each worker still owns
// its own instance, document bytes and frames.
type Cached = { base: string | undefined; module: object }
type ModuleKind = 'pdf' | 'layout' | 'security' | 'writer'
const compiled: { [kind in ModuleKind]?: Cached } = {}

export function cachedModule(
    kind: ModuleKind,
    base: string | undefined,
): object | undefined {
    const entry = compiled[kind]
    return entry?.base === base ? entry?.module : undefined
}

/** Keeps what a worker returned, if it had to compile the module. */
export function keepModule(
    kind: ModuleKind,
    base: string | undefined,
    module: object | undefined,
): void {
    if (module) compiled[kind] = { base, module }
}

// A page compiles the PDF engine while the worker script loads, instead of
// after it, and sends the module with the open request. `null` marks a
// page that cannot compile it: a failed download or a server without the
// application/wasm type. Its worker compiles the engine and applies its own
// checks and policy.
interface Compilation {
    readonly done: Promise<void>
    readonly controller: AbortController
    /** A document needs it; until then `stopEngine()` may end it. */
    isNeeded: boolean
}
type Compilations = Map<string | undefined, Compilation | null>
const compiling: Record<'pdf' | 'writer', Compilations> = {
    pdf: new Map(),
    writer: new Map(),
}

/** The compilation of the PDF engine on this page, if there is one. */
export function pageCompilation(
    base: string | undefined,
): Promise<void> | undefined {
    return compiling.pdf.get(base)?.done
}

// A page under a policy without 'wasm-unsafe-eval' may not compile
// WebAssembly, and Firefox cannot pass it a compiled module either: the reply
// that carries one fails with `messageerror` (#392). Its workers compile
// the engines. An empty module tells once whether the page may.
let pageCompiles: boolean | undefined

export function mayCompile(): boolean {
    try {
        pageCompiles ??= !!new WebAssembly.Module(
            Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0),
        )
    } catch {
        pageCompiles = false
    }
    return pageCompiles
}

function moduleUrl(kind: 'pdf' | 'writer', base: string | undefined): URL {
    if (kind === 'writer')
        return base === undefined
            ? new URL(
                  '../wasm/pkg/rentnerpdf_viewer_writer.wasm',
                  import.meta.url,
              )
            : assetUrl('wasm/pkg/rentnerpdf_viewer_writer.wasm', base)
    return base === undefined
        ? new URL('../wasm/pkg/rentnerpdf_viewer.wasm', import.meta.url)
        : assetUrl('wasm/pkg/rentnerpdf_viewer.wasm', base)
}

function compileOnPage(
    kind: 'pdf' | 'writer',
    base: string | undefined,
    isNeeded: boolean,
): boolean {
    const page = globalThis as {
        readonly document?: unknown
        readonly WebAssembly?: {
            compileStreaming?(source: unknown): Promise<object>
        }
    }
    const started = compiling[kind]
    const entry = started.get(base)
    if (
        entry === null ||
        page.document === undefined ||
        !page.WebAssembly?.compileStreaming ||
        !mayCompile()
    )
        return false
    if (entry) {
        entry.isNeeded ||= isNeeded
        return true
    }
    const controller = new AbortController()
    const { signal } = controller
    const done = page.WebAssembly.compileStreaming(
        fetch(moduleUrl(kind, base), { signal }),
    ).then(
        (module) => keepModule(kind, base, module),
        () => {
            if (!signal.aborted) started.set(base, null)
        },
    )
    started.set(base, { done, controller, isNeeded })
    return true
}

/**
 * Loads the PDF engine on this page for a file that is probably a PDF. It
 * needs no worker, so nothing happens on a page that cannot compile it.
 */
export function startEngine(base: string | undefined): void {
    if (!cachedModule('pdf', base)) compileOnPage('pdf', base, false)
}

/** Ends what `startEngine()` loads, unless a document needs it by now. */
export function stopEngine(base: string | undefined): void {
    const entry = compiling.pdf.get(base)
    if (!entry || entry.isNeeded || cachedModule('pdf', base)) return
    compiling.pdf.delete(base)
    entry.controller.abort()
}

// Keep the literal Worker and URL together. Bundlers can then emit the
// worker and follow its own WASM and font references, including hashed URLs.
export function createWorker(base: string | undefined): ViewerWorker {
    if (base !== undefined)
        return new Worker(assetUrl('wasm/pkg/rentnerpdf_viewer.js', base), {
            type: 'module',
        })
    return new Worker(
        new URL('../wasm/pkg/rentnerpdf_viewer.js', import.meta.url),
        { type: 'module' },
    )
}

/** Loads the engine for `worker` before it is needed. */
export function prepareEngine(
    worker: ViewerWorker | undefined,
    kind: Exclude<ModuleKind, 'security'>,
    base: string | undefined,
): void {
    if (cachedModule(kind, base)) return
    if (kind !== 'layout' && compileOnPage(kind, base, true)) return
    worker?.postMessage(
        kind === 'pdf'
            ? { type: 'prepare' }
            : { type: 'prepare', [kind]: true },
        [],
    )
}
