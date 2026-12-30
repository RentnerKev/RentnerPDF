import { abortedError, throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError, toRentnerPdfError } from '../engine/errors.ts'
import type { XmlInvoiceReadLimits } from '../invoice/Types/xml-invoice-reader.types.ts'
import { fromWorkerError } from '../worker/protocol.ts'
import { takeWorker } from './preload.ts'
import type { PdfRanges } from './ranges.ts'
import {
    cachedModule,
    createWorker,
    keepModule,
    mayCompile,
    pageCompilation,
    prepareEngine,
} from './startup.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
    ViewerFileRequest,
    ViewerInput,
    ViewerLayoutInput,
    ViewerRequest,
    ViewerResponse,
    ViewerWorker,
} from './Types/protocol.types.ts'
import type {
    PdfInitialView,
    PdfInvoiceFile,
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
} from './Types/viewer.types.ts'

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

/**
 * The worker of a document, with one synchronous WASM operation in flight. A
 * terminated worker cannot reply to its successor.
 */
export class ViewerClient {
    readonly #base: string | undefined
    #worker?: ViewerWorker
    #reject?: (error: unknown) => void
    #source?: ViewerInput
    #password?: string
    #loading?: AbortController
    #sizes?: Float64Array
    /** The worker that drew the last page. */
    #drawer?: ViewerWorker
    /**
     * How long it took, without opening the file or loading parts of it. The
     * first page of a worker does not count: the browser still compiles then.
     */
    pageTime = 0
    encrypted = false
    initialView?: PdfInitialView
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
        const worker = takeWorker(this.#base) ?? createWorker(this.#base)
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
        prepareEngine(this.#start(), kind, this.#base)
    }

    async #load(id: number, isOptional = false): Promise<ViewerInput> {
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
            if (this.#loading === controller && !isOptional) this.interrupt()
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
        // A worker that takes over reads the Blob, so the bytes can go.
        this.#source = 'pdf' in source ? { pdf: source.pdf } : source
        const base = this.#base
        const worker = this.#start()
        const kind = 'pdf' in source ? 'pdf' : 'layout'
        try {
            const pending = kind === 'pdf' && pageCompilation(base)
            if (pending) {
                await pending
                this.#checkWorker(worker)
            }
            let reply: ViewerResponse
            // A worker that opens the file again has nothing to tell about it.
            let skipsView = this.#sizes !== undefined
            for (let attempt = 0; ; attempt++) {
                // eslint-disable-next-line no-await-in-loop -- The index identifies the next required object.
                reply = await this.#request(worker, {
                    type: 'open',
                    source,
                    password,
                    partial: !!this.ranges,
                    skipsView,
                    cachedModule: cachedModule(kind, base),
                    returnModule: mayCompile(),
                    isEncrypted: this.encrypted,
                    security: cachedModule('security', base),
                })
                this.#checkWorker(worker)
                if (
                    reply.type !== 'locked' &&
                    reply.type !== 'missing' &&
                    reply.type !== 'opened'
                )
                    throw new Error('Expected PDF viewer to open')
                keepModule(kind, base, reply.cachedModule)
                if (reply.type === 'locked') {
                    this.encrypted = true
                    throw new PdfPasswordError(password !== undefined)
                }
                if (reply.type === 'opened') {
                    // A worker that takes over needs it to open the file again.
                    keepModule('security', base, reply.security)
                    break
                }
                // Its pages do not wait long for how the file asks to be opened.
                if (
                    reply.isOptional &&
                    (attempt > 2 || !this.ranges?.has(reply.id))
                ) {
                    skipsView = true
                    continue
                }
                try {
                    // eslint-disable-next-line no-await-in-loop -- Fetch only bytes needed by this open attempt.
                    source = await this.#load(
                        attempt < 6 ? reply.id : 0,
                        reply.isOptional,
                    )
                } catch (error) {
                    // The connection failed, but the pages are already there.
                    if (
                        !reply.isOptional ||
                        error instanceof RentnerPdfError ||
                        worker !== this.#worker
                    )
                        throw error
                    skipsView = true
                }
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
            if (!skipsView) this.initialView = reply.initialView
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
            const started = performance.now()
            // eslint-disable-next-line no-await-in-loop -- The operation must wait for all required ranges.
            const reply = await this.#request(worker, request)
            if (reply.type === 'rendered') {
                if (this.#drawer === worker)
                    this.pageTime = performance.now() - started
                this.#drawer = worker
            }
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
        kind?: PdfPageKind,
    ): Promise<PdfPageFrame | PdfPageBitmap> {
        const reply = await this.#run({ type: 'render', index, scale, kind })
        if (reply.type !== 'rendered')
            throw new Error('Expected PDF viewer pixels')
        this.ranges?.finish()
        return reply.frame
    }

    async content(index: number): Promise<PdfPageContent> {
        const reply = await this.#run({ type: 'content', index })
        if (reply.type !== 'content')
            throw new Error('Expected PDF page content')
        if (reply.content.fields?.some(({ readOnly }) => !readOnly))
            this.prepareWriter()
        return reply.content
    }

    /**
     * Loads the writer once there can be something to save. Its URL may stop
     * working while somebody fills in a form: the token of a signed URL
     * expires, or a new release of the app replaces the file.
     */
    prepareWriter(): void {
        if (!this.encrypted) prepareEngine(this.#worker, 'writer', this.#base)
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
        const writer = isChanged
            ? cachedModule('writer', this.#base)
            : undefined
        const reply = await this.#run(
            isChanged && 'pdf' in source
                ? {
                      type: 'fill',
                      pdf: source.pdf,
                      values: values ?? {},
                      fonts,
                      annotations,
                      parts,
                      writer,
                  }
                : { type: 'export', source, annotations, parts, writer },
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
        this.ranges?.close()
        this.ranges = undefined
        this.#password = undefined
        this.#sizes = undefined
        this.interrupt()
    }
}
