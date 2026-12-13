import {
    abortedError,
    subscribeAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { assetUrl, resolveAssetBaseUrl } from '../engine/asset-base.ts'
import { encodeDocument } from '../engine/encode.ts'
import { RentnerPdfError, toRentnerPdfError } from '../engine/errors.ts'
import { prepareInput } from '../engine/prepare.ts'
import { fromWorkerError } from '../worker/protocol.ts'
import { createDocument } from './document.ts'
import type {
    ViewerInput,
    ViewerRequest,
    ViewerResponse,
    ViewerWorker,
} from './Types/protocol.ts'
import type {
    OpenPdfOptions,
    PdfPageFrame,
    PdfSource,
    PdfViewerDocument,
} from './Types/viewer.ts'

declare const Worker: new (
    url: URL,
    options: { type: 'module' },
) => ViewerWorker

// Keep only the last compiled module. Instances, document bytes and frames
// are private to each viewer. A replacement worker needs no second download.
let compiled: { base: string; module: object } | undefined

async function snapshot(
    source: PdfSource,
    signal?: AbortSignal,
): Promise<ViewerInput> {
    if (source instanceof Uint8Array || source instanceof ArrayBuffer) {
        if (source.byteLength === 0)
            throw new RentnerPdfError('INVALID_DOCUMENT', 'empty PDF')
        if (source.byteLength > 128 * 1024 * 1024)
            throw new RentnerPdfError(
                'LIMIT_EXCEEDED',
                'PDF exceeds the viewer input limit',
            )
        // A Blob snapshots just this view, can be cloned without copying a
        // large file on every restart, and never detaches the caller's bytes.
        const bytes =
            source instanceof Uint8Array &&
            !(source.buffer instanceof ArrayBuffer)
                ? new Uint8Array(source)
                : (source as ArrayBuffer | Uint8Array<ArrayBuffer>)
        return { pdf: new Blob([bytes]) }
    }
    const { document, locate } = await prepareInput(source.document, signal)
    throwIfAborted(signal)
    try {
        // Request privately owned asset views, also for subsequent restarts.
        return { layout: encodeDocument(document, []) }
    } catch (error) {
        throw toRentnerPdfError(error, locate)
    }
}

/** One synchronous WASM operation in flight. A terminated worker cannot reply to its successor. */
class ViewerClient {
    #worker?: ViewerWorker
    #reject?: (error: unknown) => void
    #source?: ViewerInput

    constructor(
        source: ViewerInput,
        private readonly base: string,
    ) {
        this.#source = source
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
                        // A trap can leave Rust's instance in an unusable state.
                        if (data.error.name === 'RuntimeError') this.interrupt()
                        reject(toRentnerPdfError(fromWorkerError(data.error)))
                    } else if (
                        data?.type === 'opened' ||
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

    async open(): Promise<Float64Array<ArrayBuffer>> {
        if (!this.#source) throw abortedError(undefined)
        const worker = new Worker(
            assetUrl('wasm/pkg/rentnerpdf_viewer.js', this.base),
            { type: 'module' },
        )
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
        try {
            const reply = await this.#request(worker, {
                type: 'open',
                source: this.#source,
                base: this.base,
                module:
                    compiled?.base === this.base ? compiled.module : undefined,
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
            if (reply.module)
                compiled = { base: this.base, module: reply.module }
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
 * Opens a browser viewer backed by a dedicated Rust/WASM worker. Pass PDF
 * bytes or `{ document }` to lay out RentnerPDF input once and paint pages
 * directly from the display list. Call `close()` when finished.
 *
 * ```ts
 * const pdf = await openPdf(bytes, { assetBaseUrl: '/rentnerpdf/' })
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
    const base =
        resolveAssetBaseUrl(assetBaseUrl) ??
        new URL(/* @vite-ignore */ '../', import.meta.url).href
    const input = await snapshot(source, signal)
    throwIfAborted(signal)
    const client = new ViewerClient(input, base)
    const unsubscribe =
        signal &&
        subscribeAbort(signal, () =>
            client.interrupt(abortedError(signal.reason)),
        )
    try {
        const sizes = await client.open()
        throwIfAborted(signal)
        return createDocument(client, sizes, cacheBytes)
    } catch (error) {
        client.close()
        throw error
    } finally {
        unsubscribe?.()
    }
}
