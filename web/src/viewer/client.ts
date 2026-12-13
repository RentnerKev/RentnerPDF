import {
    abortedError,
    subscribeAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { toRentnerPdfError } from '../engine/errors.ts'
import { fromWorkerError } from '../worker/protocol.ts'
import { createDocument } from './document.ts'
import { snapshot } from './source.ts'
import type {
    ViewerInput,
    ViewerRequest,
    ViewerResponse,
    ViewerWorker,
} from './Types/protocol.ts'
import type {
    OpenPdfOptions,
    PdfPageContent,
    PdfPageFrame,
    PdfSource,
    PdfViewerDocument,
} from './Types/viewer.ts'

declare const Worker: new (
    url: URL,
    options: { type: 'module' },
) => ViewerWorker

// Bound the cache to one module per input kind. Each worker still owns
// its own instance, document bytes and frames.
type Cached = { base: string | undefined; module: object }
const compiled: { pdf?: Cached; layout?: Cached } = {}

function cachedModule(kind: keyof typeof compiled, base: string | undefined) {
    const entry = compiled[kind]
    return entry?.base === base ? entry?.module : undefined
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

/** One synchronous WASM operation in flight. A terminated worker cannot reply to its successor. */
class ViewerClient {
    #worker?: ViewerWorker
    #reject?: (error: unknown) => void
    #source?: ViewerInput

    constructor(private readonly base: string | undefined) {}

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
                        // A trap can leave Rust's instance in an unusable state.
                        if (data.error.name === 'RuntimeError') this.interrupt()
                        reject(toRentnerPdfError(fromWorkerError(data.error)))
                    } else if (
                        data?.type === 'opened' ||
                        data?.type === 'content' ||
                        data?.type === 'exported' ||
                        data?.type === 'rendered'
                    )
                        resolve(data)
                    else reject(new Error('Invalid PDF viewer reply'))
                },
                { once: true },
            )
            worker.postMessage(request, [])
        })
    }

    #start(): ViewerWorker {
        if (this.#worker) return this.#worker
        const worker = createWorker(this.base)
        this.#worker = worker
        worker.addEventListener('error', (event) => {
            event.preventDefault()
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

    // Overlap worker startup and any cold compilation with the PDF request.
    prepare(): void {
        const worker = this.#start()
        if (!cachedModule('pdf', this.base))
            worker.postMessage({ type: 'prepare' }, [])
    }

    async open(source = this.#source): Promise<Float64Array<ArrayBuffer>> {
        if (!source) throw abortedError(undefined)
        this.#source = source
        const worker = this.#start()
        const kind = 'pdf' in source ? 'pdf' : 'layout'
        try {
            const reply = await this.#request(worker, {
                type: 'open',
                source,
                cachedModule: cachedModule(kind, this.base),
            })
            if (
                reply.type !== 'opened' ||
                !(reply.sizes instanceof Float64Array) ||
                !reply.sizes.length ||
                reply.sizes.length % 2 !== 0 ||
                !reply.sizes.every(
                    (length) => Number.isFinite(length) && length > 0,
                )
            )
                throw new Error('Invalid PDF viewer page dimensions')
            if (reply.cachedModule)
                compiled[kind] = { base: this.base, module: reply.cachedModule }
            return reply.sizes
        } catch (error) {
            if (worker === this.#worker) this.interrupt()
            throw error
        }
    }

    async render(index: number, scale: number): Promise<PdfPageFrame> {
        if (!this.#worker) await this.open()
        const worker = this.#worker
        if (!worker) throw abortedError(undefined)
        const reply = await this.#request(worker, {
            type: 'render',
            index,
            scale,
        })
        if (reply.type !== 'rendered')
            throw new Error('Expected PDF viewer pixels')
        return reply.frame
    }

    async content(index: number): Promise<PdfPageContent> {
        if (!this.#worker) await this.open()
        if (!this.#worker) throw abortedError(undefined)
        const reply = await this.#request(this.#worker, {
            type: 'content',
            index,
        })
        if (reply.type !== 'content')
            throw new Error('Expected PDF page content')
        return reply.content
    }

    async file(): Promise<Blob> {
        const source = this.#source
        if (!source) throw abortedError(undefined)
        if ('pdf' in source)
            return source.pdf.slice(0, source.pdf.size, 'application/pdf')
        if (!this.#worker) await this.open()
        if (!this.#worker) throw abortedError(undefined)
        const reply = await this.#request(this.#worker, {
            type: 'export',
            layout: source.layout,
        })
        if (reply.type !== 'exported') throw new Error('Expected a PDF file')
        return reply.pdf
    }

    // No cross-origin isolation or shared memory required. Stopping the
    // worker interrupts even a synchronous raster call, unlike postMessage.
    interrupt(error: unknown = abortedError(undefined)): void {
        const worker = this.#worker
        this.#worker = undefined
        if (!worker) return
        worker.terminate()
        this.#reject?.(error)
        this.#reject = undefined
    }

    close(): void {
        this.#source = undefined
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
export async function openPdf(
    source: PdfSource,
    {
        assetBaseUrl,
        signal,
        cacheBytes = 32 * 1024 * 1024,
    }: OpenPdfOptions = {},
): Promise<PdfViewerDocument> {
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
        const input = await snapshot(source, signal, () => client.prepare())
        throwIfAborted(signal)
        const sizes = await client.open(input)
        throwIfAborted(signal)
        return createDocument(client, sizes, cacheBytes)
    } catch (error) {
        client.close()
        throw error
    } finally {
        unsubscribe?.()
    }
}
