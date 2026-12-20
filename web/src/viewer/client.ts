import {
    abortedError,
    subscribeAbort,
    raceAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { toRentnerPdfError } from '../engine/errors.ts'
import type { XmlInvoiceReadLimits } from '../invoice/Types/xml-invoice-reader.ts'
import { fromWorkerError } from '../worker/protocol.ts'
import { createDocument, type ViewerXmlFile } from './document.ts'
import type { PdfRanges } from './ranges.ts'
import { snapshot, type ViewerXmlInput } from './source.ts'
import type {
    ViewerFileRequest,
    ViewerInput,
    ViewerLayoutInput,
    ViewerRequest,
    ViewerResponse,
    ViewerWorker,
} from './Types/protocol.ts'
import type {
    OpenPdfOptions,
    PdfInvoiceFile,
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
    PdfSource,
    PdfViewerDocument,
} from './Types/viewer.ts'
import { isXmlSource } from './xml-source.ts'

declare const Worker: new (
    url: URL,
    options: { type: 'module' },
) => ViewerWorker
declare const WebAssembly: { Module: new (bytes: Uint8Array) => object }

// Bound the cache to one module per input kind. Each worker still owns
// its own instance, document bytes and frames.
type Cached = { base: string | undefined; module: object }
const compiled: { pdf?: Cached; layout?: Cached } = {}

function cachedModule(kind: keyof typeof compiled, base: string | undefined) {
    const entry = compiled[kind]
    return entry?.base === base ? entry?.module : undefined
}

// A page compiles the PDF engine while the worker script loads, instead of
// after it, and sends the module with the open request. `null` marks a
// page that cannot compile it: a failed download or a server without the
// application/wasm type. Its worker compiles the engine and applies its own
// checks and policy.
const compiling = new Map<string | undefined, Promise<void> | null>()

// A page under a policy without 'wasm-unsafe-eval' may not compile
// WebAssembly, and Firefox cannot pass it a compiled module either: the reply
// that carries one fails with `messageerror` (#392). Its workers compile
// the engines. An empty module tells once whether the page may.
let pageCompiles: boolean | undefined

function mayCompile(): boolean {
    try {
        pageCompiles ??= !!new WebAssembly.Module(
            Uint8Array.of(0, 97, 115, 109, 1, 0, 0, 0),
        )
    } catch {
        pageCompiles = false
    }
    return pageCompiles
}

function viewerWasmUrl(base: string | undefined): URL {
    if (base !== undefined)
        return assetUrl('wasm/pkg/rentnerpdf_viewer.wasm', base)
    return new URL('../wasm/pkg/rentnerpdf_viewer.wasm', import.meta.url)
}

function compileOnPage(base: string | undefined): boolean {
    const page = globalThis as {
        readonly document?: unknown
        readonly WebAssembly?: {
            compileStreaming?(source: unknown): Promise<object>
        }
    }
    const entry = compiling.get(base)
    if (
        entry === null ||
        page.document === undefined ||
        !page.WebAssembly?.compileStreaming ||
        !mayCompile()
    )
        return false
    if (entry === undefined)
        compiling.set(
            base,
            page.WebAssembly.compileStreaming(fetch(viewerWasmUrl(base))).then(
                (module) => void (compiled.pdf = { base, module }),
                () => void compiling.set(base, null),
            ),
        )
    return true
}

/**
 * The invoice reader for the invoice tab: under `assetBaseUrl`, or the copy
 * that bundlers emit next to the viewer's files for this literal URL. The
 * worker reads with its own copy where the page cannot instantiate it.
 */
function invoiceWasmUrl(base: string | undefined): URL {
    if (base !== undefined)
        return assetUrl('wasm/pkg/rentnerpdf_invoice.wasm', base)
    return new URL('../wasm/pkg/rentnerpdf_invoice.wasm', import.meta.url)
}

// Keep the literal Worker and URL together. Bundlers can then emit the
// worker and follow its own WASM and font references, including hashed URLs.
function createWorker(base: string | undefined): ViewerWorker {
    if (base !== undefined)
        return new Worker(assetUrl('wasm/pkg/rentnerpdf_viewer.js', base), {
            type: 'module',
        })
    return new Worker(
        new URL('../wasm/pkg/rentnerpdf_viewer.js', import.meta.url),
        { type: 'module' },
    )
}

function exportedPdf(reply: ViewerResponse): Blob {
    if (reply.type !== 'exported') throw new Error('Expected a PDF file')
    return reply.pdf
}

export class PdfPasswordError extends Error {
    override readonly name = 'PdfPasswordError'
    readonly code: 'PASSWORD_REQUIRED' | 'INCORRECT_PASSWORD'
    constructor(readonly incorrect: boolean) {
        super(incorrect ? 'Incorrect PDF password' : 'PDF password required')
        this.code = incorrect ? 'INCORRECT_PASSWORD' : 'PASSWORD_REQUIRED'
    }
}

/** One synchronous WASM operation in flight. A terminated worker cannot reply to its successor. */
class ViewerClient {
    readonly #base: string | undefined
    #worker?: ViewerWorker
    #reject?: (error: unknown) => void
    #source?: ViewerInput
    #password?: string
    #loading?: AbortController
    #sizes?: Float64Array
    encrypted = false
    ranges?: PdfRanges

    constructor(base: string | undefined) {
        this.#base = base
    }

    #checkWorker(
        worker: ViewerWorker | undefined,
    ): asserts worker is ViewerWorker {
        if (!worker || worker !== this.#worker) throw abortedError(undefined)
    }

    #request(
        worker: ViewerWorker,
        request: ViewerRequest,
    ): Promise<ViewerResponse> {
        return new Promise((resolve, reject) => {
            this.#reject = reject
            worker.addEventListener(
                'message',
                ({ data }) => {
                    if (this.#worker !== worker) return
                    this.#reject = undefined
                    if (data?.type === 'failed') {
                        if (data.error?.name === 'RuntimeError')
                            this.interrupt()
                        reject(toRentnerPdfError(fromWorkerError(data.error)))
                    } else if (typeof data?.type === 'string') resolve(data)
                    else reject(new Error('Invalid PDF viewer reply'))
                },
                { once: true },
            )
            try {
                worker.postMessage(request, [])
            } catch (error) {
                this.interrupt(error)
                reject(error)
            }
        })
    }

    #start(): ViewerWorker {
        if (this.#worker) return this.#worker
        const worker = createWorker(this.#base)
        this.#worker = worker
        worker.addEventListener('error', (event) => {
            event.preventDefault?.()
            if (worker === this.#worker)
                this.interrupt(
                    new Error(
                        event.message || 'PDF viewer worker failed to load',
                    ),
                )
        })
        worker.addEventListener('messageerror', () => {
            if (worker === this.#worker)
                this.interrupt(new Error('Cannot read PDF viewer reply'))
        })
        return worker
    }

    // Overlap worker startup and cold WASM/font loading with input preparation.
    prepare(kind: 'pdf' | 'layout' = 'pdf'): void {
        const worker = this.#start()
        if (cachedModule(kind, this.#base)) return
        if (kind === 'pdf' && compileOnPage(this.#base)) return
        worker.postMessage(
            kind === 'layout'
                ? { type: 'prepare', layout: true }
                : { type: 'prepare' },
            [],
        )
    }

    async #load(id: number): Promise<ViewerInput> {
        const controller = new AbortController()
        const ranges = this.ranges
        if (!ranges) throw abortedError(undefined)
        this.#loading = controller
        try {
            const pdf = await ranges.load(id, controller.signal)
            throwIfAborted(controller.signal)
            if (ranges.complete) this.ranges = undefined
            this.#source = { pdf }
            return this.#source
        } catch (error) {
            // A missing reference may have left an empty page in the native
            // cache. Retry against a fresh instance after a network failure.
            if (this.#loading === controller) this.interrupt()
            throw error
        } finally {
            if (this.#loading === controller) this.#loading = undefined
        }
    }

    async open(
        source = this.#source,
        password = this.#password,
    ): Promise<Float64Array<ArrayBuffer>> {
        if (!source) throw abortedError(undefined)
        this.#source = source
        const worker = this.#start()
        const kind = 'pdf' in source ? 'pdf' : 'layout'
        try {
            const pending = kind === 'pdf' && compiling.get(this.#base)
            if (pending) {
                await pending
                this.#checkWorker(worker)
            }
            let reply: ViewerResponse
            for (let attempt = 0; ; attempt++) {
                // eslint-disable-next-line no-await-in-loop -- The index identifies the next required object.
                reply = await this.#request(worker, {
                    type: 'open',
                    source,
                    password,
                    partial: !!this.ranges,
                    cachedModule: cachedModule(kind, this.#base),
                    returnModule: mayCompile(),
                })
                this.#checkWorker(worker)
                if (
                    reply.type !== 'locked' &&
                    reply.type !== 'missing' &&
                    reply.type !== 'opened'
                )
                    throw new Error('Expected PDF viewer to open')
                if (reply.cachedModule)
                    compiled[kind] = {
                        base: this.#base,
                        module: reply.cachedModule,
                    }
                if (reply.type === 'locked')
                    throw new PdfPasswordError(password !== undefined)
                if (reply.type === 'opened') break
                // eslint-disable-next-line no-await-in-loop -- Fetch only bytes needed by this open attempt.
                source = await this.#load(attempt < 6 ? reply.id : 0)
                this.#checkWorker(worker)
            }
            if (
                !(reply.sizes instanceof Float64Array) ||
                !reply.sizes.length ||
                reply.sizes.length % 2 !== 0 ||
                !reply.sizes.every(
                    (length) => Number.isFinite(length) && length > 0,
                )
            )
                throw new Error('Invalid PDF viewer page dimensions')
            const sizes = this.#sizes
            if (
                sizes &&
                (sizes.length !== reply.sizes.length ||
                    !reply.sizes.every((size, i) => size === sizes[i]))
            )
                throw new Error('PDF page dimensions changed while loading')
            this.#sizes = reply.sizes
            this.encrypted = reply.encrypted
            this.#password = reply.encrypted ? password : undefined
            return reply.sizes
        } catch (error) {
            if (worker === this.#worker && !(error instanceof PdfPasswordError))
                this.interrupt()
            throw error
        }
    }

    async #run(
        request: ViewerRequest,
        reopen = false,
    ): Promise<ViewerResponse> {
        let worker = this.#worker
        if (!worker || reopen) {
            // Pin this attempt before yielding. Cancellation can start a new
            // worker between the open reply and the pending request.
            const opened = this.open()
            worker = this.#worker
            await opened
        }
        for (let attempt = 0; ; attempt++) {
            this.#checkWorker(worker)
            // eslint-disable-next-line no-await-in-loop -- The operation must wait for all required ranges.
            const reply = await this.#request(worker, request)
            if (reply.type !== 'missing') return reply
            this.#checkWorker(worker)
            // eslint-disable-next-line no-await-in-loop -- A missing object can point to another remote object.
            const source = await this.#load(attempt < 6 ? reply.id : 0)
            this.#checkWorker(worker)
            // eslint-disable-next-line no-await-in-loop -- Reopen before retrying the pending operation.
            await this.open(source)
        }
    }

    async render(
        index: number,
        scale: number,
        isTransparent = false,
    ): Promise<PdfPageFrame> {
        const reply = await this.#run({
            type: 'render',
            index,
            scale,
            ...(isTransparent && { isTransparent }),
        })
        if (reply.type !== 'rendered')
            throw new Error('Expected PDF viewer pixels')
        return reply.frame
    }

    async content(index: number): Promise<PdfPageContent> {
        const reply = await this.#run({ type: 'content', index })
        if (reply.type !== 'content')
            throw new Error('Expected PDF page content')
        return reply.content
    }

    async outline(): Promise<readonly PdfOutlineItem[]> {
        const reply = await this.#run({ type: 'outline' })
        if (reply.type !== 'outline') throw new Error('Expected PDF bookmarks')
        return reply.items
    }

    async invoice(): Promise<PdfInvoiceFile | undefined> {
        const source = this.#source
        if (source && 'layout' in source) return source.layout.invoice
        const reply = await this.#run({ type: 'invoice' })
        if (reply.type !== 'invoice') throw new Error('Expected invoice data')
        return reply.file
    }

    async readInvoice(
        xml: Uint8Array | string,
        limits: XmlInvoiceReadLimits,
        validate?: boolean,
    ): Promise<string> {
        const request: ViewerRequest = {
            type: 'readInvoice',
            xml,
            limits,
            validate,
        }
        // Without a document, the worker loads the invoice reader alone.
        const reply = await (this.#source
            ? this.#run(request)
            : this.#request(this.#start(), request))
        if (reply.type !== 'invoiceReading')
            throw new Error('Expected a reading of invoice data')
        return reply.json
    }

    /** The PDF of a layout, from a worker without a document. */
    async writeLayout(layout: ViewerLayoutInput): Promise<Blob> {
        return exportedPdf(
            await this.#request(this.#start(), { type: 'writeLayout', layout }),
        )
    }

    async file({
        values,
        fonts,
        annotations,
        parts,
    }: ViewerFileRequest): Promise<Blob> {
        const hasEdits = Boolean(values && Object.keys(values).length)
        const isChanged = hasEdits || annotations !== undefined
        const partial = !!this.ranges
        if (partial) {
            const worker = this.#worker
            const source = await this.#load(0)
            if (source !== this.#source || worker !== this.#worker)
                throw abortedError(undefined)
            if (!isChanged) this.interrupt()
        }
        const source = this.#source
        if (!source) throw abortedError(undefined)
        if ('pdf' in source) {
            if (!isChanged && !parts)
                return source.pdf.slice(0, source.pdf.size, 'application/pdf')
            if (isChanged && this.encrypted)
                throw new Error(
                    hasEdits
                        ? 'Cannot modify encrypted PDF forms'
                        : 'Cannot annotate encrypted PDFs',
                )
        } else if (hasEdits)
            throw new Error('Cannot modify forms on a direct layout')
        const reply = await this.#run(
            isChanged && 'pdf' in source
                ? {
                      type: 'fill',
                      values: values ?? {},
                      fonts,
                      annotations,
                      parts,
                  }
                : { type: 'export', source, annotations, parts },
            partial,
        )
        return exportedPdf(reply)
    }

    // No cross-origin isolation or shared memory required. Stopping the
    // worker interrupts even a synchronous raster call, unlike postMessage.
    interrupt(error: unknown = abortedError(undefined)): void {
        this.#loading?.abort(error)
        const worker = this.#worker
        this.#worker = undefined
        if (!worker) return
        worker.terminate()
        this.#reject?.(error)
        this.#reject = undefined
    }

    close(): void {
        this.#source = undefined
        this.ranges = undefined
        this.#password = undefined
        this.#sizes = undefined
        this.interrupt()
    }
}

/**
 * Opens a browser viewer backed by a dedicated Rust/WASM worker. Pass a URL,
 * File, Blob, PDF bytes or `{ document }` to lay out RentnerPDF input once and paint pages
 * directly from the display list. Call `close()` when finished.
 *
 * ```ts
 * import { openPdf } from '@rentnerkev/pdf/viewer/core'
 *
 * const pdf = await openPdf('/invoice.pdf')
 * try {
 *     const { rgba, width, height } = await pdf.renderPage(0, { scale: 1.5 })
 *     context.putImageData(new ImageData(rgba, width, height), 0, 0)
 * } finally {
 *     pdf.close()
 * }
 * ```
 */
export function openPdf(
    source: PdfSource,
    options: OpenPdfOptions = {},
): Promise<PdfViewerDocument> {
    return openSource(source, options)
}

/**
 * `openPdf()` for `PdfViewer`: a source whose first bytes are XML comes back
 * as the XML, with no worker or PDF engine loaded.
 */
export async function openViewerSource(
    source: PdfSource,
    options: OpenPdfOptions,
): Promise<PdfViewerDocument | ViewerXmlFile> {
    const opened = await openSource(source, options, isXmlSource)
    return 'xml' in opened
        ? xmlFile(opened.xml, resolveAssetBaseUrl(options.assetBaseUrl))
        : opened
}

/** Runs `task` in a worker of its own, which the signal stops. */
async function inOwnWorker<T>(
    base: string | undefined,
    signal: AbortSignal | undefined,
    task: (client: ViewerClient) => Promise<T>,
): Promise<T> {
    throwIfAborted(signal)
    const client = new ViewerClient(base)
    const unsubscribe =
        signal &&
        subscribeAbort(signal, () =>
            client.interrupt(abortedError(signal.reason)),
        )
    try {
        return await task(client)
    } finally {
        unsubscribe?.()
        client.close()
    }
}

/**
 * XML that the page reads and validates with the viewer's copy of the
 * reader, or else in a worker that loads only the reader. A worker of its
 * own also writes the PDF of the invoice.
 */
const xmlFile = (xml: Blob, base: string | undefined): ViewerXmlFile => ({
    xml,
    reader: {
        wasm: invoiceWasmUrl(base),
        read: (input, limits, options = {}) =>
            inOwnWorker(base, options.signal, (client) =>
                client.readInvoice(input, limits, options.validate),
            ),
    },
    write: (layout, { signal } = {}) =>
        inOwnWorker(base, signal, (client) => client.writeLayout(layout)),
})

function openSource(
    source: PdfSource,
    options: OpenPdfOptions,
): Promise<PdfViewerDocument>
function openSource(
    source: PdfSource,
    options: OpenPdfOptions,
    isXml: (head: Blob) => Promise<boolean>,
): Promise<PdfViewerDocument | ViewerXmlInput>
async function openSource(
    source: PdfSource,
    {
        assetBaseUrl,
        signal,
        password,
        onPassword,
        onProgress,
        rangeRequests = true,
        cacheBytes = 32 * 1024 * 1024,
    }: OpenPdfOptions,
    isXml?: (head: Blob) => Promise<boolean>,
): Promise<PdfViewerDocument | ViewerXmlInput> {
    throwIfAborted(signal)
    if (!Number.isSafeInteger(cacheBytes) || cacheBytes < 0)
        throw new RangeError('cacheBytes must be a non-negative safe integer')
    const base = resolveAssetBaseUrl(assetBaseUrl)
    const client = new ViewerClient(base)
    const unsubscribe =
        signal &&
        subscribeAbort(signal, () =>
            client.interrupt(abortedError(signal.reason)),
        )
    try {
        const input = await snapshot(
            source,
            signal,
            (kind) => client.prepare(kind),
            {
                onProgress,
                onRanges: rangeRequests
                    ? (ranges) => {
                          client.ranges = ranges
                      }
                    : undefined,
            },
            isXml,
        )
        if ('xml' in input) {
            // A path that names a PDF has started the engine: stop it.
            client.close()
            return input
        }
        let supplied = password
        for (;;) {
            throwIfAborted(signal)
            try {
                // eslint-disable-next-line no-await-in-loop -- Retry only with a password provided by the caller.
                const sizes = await client.open(input, supplied)
                throwIfAborted(signal)
                return createDocument(
                    client,
                    sizes,
                    cacheBytes,
                    invoiceWasmUrl(base),
                )
            } catch (error) {
                throwIfAborted(signal)
                if (!(error instanceof PdfPasswordError) || !onPassword)
                    throw error
                // eslint-disable-next-line no-await-in-loop -- Keep the immutable file while awaiting the user's next input.
                supplied = await raceAbort(
                    Promise.resolve(onPassword(error.incorrect)),
                    signal,
                )
                if (typeof supplied !== 'string') throw error
            }
        }
    } catch (error) {
        client.close()
        throw error
    } finally {
        unsubscribe?.()
    }
}
