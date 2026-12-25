// Keeps a preview up to date with its input. The newest input wins: its
// answer replaces whatever is on the screen, and what is older stops.
import {
    abortedError,
    raceAbort,
    subscribeAbort,
    throwIfAborted,
} from '../engine/abort.ts'
import { isLocalPreview } from '../engine/preview.ts'
import type {
    PdfFileOptions,
    PdfPageOptions,
    PdfPageSize,
    RenderPageOptions,
} from '../viewer/Types/viewer.types.ts'
import { isPdf, listVersion, pdfBlob, readAnswer } from './answer.ts'
import { PreviewCache } from './cache.ts'
import { findDamage } from './damage.ts'
import { decodeDrawList } from './decode.ts'
import { LiveDocument, type PageSource } from './document.ts'
import {
    drawLetterheads,
    letterheadScale,
    settleLetterheads,
} from './letterhead.ts'
import { detailOf, PagePainter } from './paint.ts'
import {
    knownContent,
    pagesRequest,
    pdfRequest,
    PREVIEW_VERSION,
    type KnownContent,
    type PageRange,
} from './request.ts'
import type { Canvas } from './Types/canvas.types.ts'
import type { DrawList, Op, PreviewPage } from './Types/draw-list.types.ts'
import type { PageView, PreviewSessionOptions } from './Types/session.types.ts'

/**
 * Requests to a server overlap: on a connection with a long round trip, one
 * at a time would show every keystroke later.
 */
const MAX_REMOTE_JOBS = 3
/** A PDF replaces the whole frame, so it waits for a pause in the typing. */
const PDF_DELAY_MS = 200
/** So does the next try after `MAX_FAILURES` inputs that failed in a row. */
const FAILURE_DELAY_MS = 1000
const MAX_FAILURES = 3
/**
 * A search asks for one page after another: when a request has failed, the
 * next pages fail without one for this long.
 */
const BACKGROUND_PAUSE_MS = 1000
const FIRST_PAGES: PageRange = { first: 0, count: 3 }
const EVERY_PAGE: PageRange = { first: 0, count: 0 }
/** Search and thumbnails read pages in groups: each request is a layout. */
const BACKGROUND_PAGES = 32
/** Pages a document keeps besides the cache. */
const MAX_KEPT_PAGES = 24
/** Pixels per point of letterheads, so that small zoom steps reuse them. */
const RASTER_SCALES = [1, 1.5, 2, 3, 4]
const DEFAULT_RASTER_SCALE = 2

interface Revision<Input> {
    readonly id: number
    readonly input: Input
}

interface Job<Input> {
    readonly revision: Revision<Input>
    /** The document that lacks pages; `undefined` for a new revision. */
    readonly document: LiveDocument | undefined
    readonly range: PageRange
    readonly known: KnownContent
    readonly scale: number
    readonly controller: AbortController
}

interface Load<Input> {
    readonly document: LiveDocument
    readonly index: number
    readonly isBackground: boolean
    job: Job<Input> | undefined
    readonly resolve: (page: PreviewPage) => void
    readonly reject: (error: unknown) => void
}

interface Painted {
    readonly ops: readonly Op[]
    readonly scale: number
    /** The same operations can draw a letterhead with more pixels. */
    readonly letterheads: number
}

function sameSizes(
    a: readonly PdfPageSize[],
    b: readonly PdfPageSize[],
): boolean {
    return (
        a.length === b.length &&
        a.every(
            ({ width, height }, index) =>
                width === b[index]?.width && height === b[index]?.height,
        )
    )
}

/** The pages of `indices` and their neighbors, which a scroll shows next. */
function pagesAround(indices: readonly number[]): PageRange {
    const first = Math.max(0, Math.min(...indices) - 1)
    return { first, count: Math.max(...indices) + 2 - first }
}

export class PreviewSession<Input> implements PageSource {
    readonly cache = new PreviewCache()
    readonly #options: PreviewSessionOptions<Input>
    readonly #painter = new PagePainter()
    readonly #painted = new WeakMap<Canvas, Painted>()
    readonly #views = new Set<PageView>()
    readonly #loads = new Set<Load<Input>>()
    readonly #jobs = new Set<Job<Input>>()
    #isConnected = false
    #latest: Revision<Input> | undefined
    #shown: Revision<Input> | undefined
    #failed: Revision<Input> | undefined
    #document: LiveDocument | undefined
    /** How many inputs have failed since the last one that did not. */
    #failures = 0
    /** Why the last pages of a document did not arrive. */
    #pause:
        { document: LiveDocument; error: unknown; until: number } | undefined
    /** One engine on this machine renders one preview after another. */
    #isLocal = true
    #showsPdf = false
    /** The engine's list cannot be drawn here: ask for the PDF at once. */
    #needsPdf = false
    #delay: ReturnType<typeof setTimeout> | undefined

    constructor(options: PreviewSessionOptions<Input>) {
        this.#options = options
    }

    connect(): void {
        this.#isConnected = true
        this.#pump()
    }

    /** Stops all work. The content stays for the next `connect`. */
    disconnect(): void {
        this.#isConnected = false
        clearTimeout(this.#delay)
        this.#delay = undefined
        for (const { controller } of this.#jobs) controller.abort()
        this.#jobs.clear()
        for (const load of this.#loads) load.reject(abortedError(undefined))
        this.#views.clear()
    }

    update(input: Input): void {
        // An effect can run again for the input it has passed on already.
        if (this.#latest !== undefined && this.#latest.input === input) return
        this.#latest = { id: (this.#latest?.id ?? 0) + 1, input }
        const isFailing = this.#failures >= MAX_FAILURES
        if (this.#showsPdf || isFailing) {
            clearTimeout(this.#delay)
            this.#delay = setTimeout(
                () => {
                    this.#delay = undefined
                    this.#pump()
                },
                isFailing ? FAILURE_DELAY_MS : PDF_DELAY_MS,
            )
        }
        this.#pump()
    }

    load(
        document: LiveDocument,
        index: number,
        { signal, priority }: PdfPageOptions,
    ): Promise<PreviewPage> {
        throwIfAborted(signal)
        const isBackground = priority === 'background'
        const pause = this.#pause
        if (
            isBackground &&
            pause?.document === document &&
            performance.now() < pause.until
        )
            return Promise.reject(pause.error)
        return new Promise((resolve, reject) => {
            let unsubscribe: (() => void) | undefined
            const settle = (): void => {
                this.#loads.delete(load)
                unsubscribe?.()
            }
            const load: Load<Input> = {
                document,
                index,
                isBackground,
                job: undefined,
                resolve(page) {
                    settle()
                    resolve(page)
                },
                reject(error) {
                    settle()
                    reject(error)
                },
            }
            this.#loads.add(load)
            if (signal !== undefined)
                unsubscribe = subscribeAbort(signal, () => {
                    load.reject(abortedError(signal.reason))
                    this.#stopUnused(load.job)
                })
            // The other pages of this frame join the same request.
            queueMicrotask(() => this.#pump())
        })
    }

    async paint(
        document: LiveDocument,
        surface: Canvas,
        index: number,
        { scale = 1, signal, priority }: RenderPageOptions,
    ): Promise<boolean> {
        throwIfAborted(signal)
        const view = { surface, index, scale }
        if (priority !== 'background' && signal !== undefined) {
            this.#views.add(view)
            subscribeAbort(signal, () => this.#views.delete(view))
        }
        const page =
            document.page(index) ??
            (await this.load(document, index, { signal, priority }))
        const isPainted = this.#paint(view, page, document.getPageSize(index))
        if (this.#isCoarse()) queueMicrotask(() => this.#pump())
        return isPainted
    }

    async export(
        { input }: LiveDocument,
        { signal }: PdfFileOptions,
    ): Promise<Blob> {
        const bytes = await this.#render(
            input as Input,
            pdfRequest(),
            signal ?? new AbortController().signal,
        )
        if (!isPdf(bytes))
            throw new Error('render did not return the requested PDF')
        return pdfBlob(bytes)
    }

    #paint(
        { surface, scale }: PageView,
        page: PreviewPage,
        size: PdfPageSize,
    ): boolean {
        const { ops } = page
        const letterheads = letterheadScale(page)
        const context = surface.getContext('2d', { alpha: false })
        if (context === null) return false
        // The size of the page in the viewer of the exported PDF.
        const width = Math.max(1, Math.ceil(size.width * scale))
        const height = Math.max(1, Math.ceil(size.height * scale))
        const last = this.#painted.get(surface)
        const isSameCanvas =
            last?.scale === scale &&
            surface.width === width &&
            surface.height === height
        const damage = findDamage(
            isSameCanvas && last.letterheads === letterheads
                ? last.ops
                : undefined,
            ops,
        )
        if (!isSameCanvas) {
            surface.width = width
            surface.height = height
        }
        if (damage !== undefined)
            this.#painter.paint(
                context,
                ops,
                scale,
                damage === 'all' ? undefined : damage,
            )
        this.#painted.set(surface, { ops, scale, letterheads })
        return true
    }

    async #render(
        input: Input,
        request: string,
        signal: AbortSignal,
    ): Promise<Uint8Array<ArrayBuffer>> {
        throwIfAborted(signal)
        const answer = await raceAbort(
            Promise.resolve(this.#options.render(input, { request, signal })),
            signal,
        )
        this.#isLocal = isLocalPreview(answer)
        return raceAbort(readAnswer(answer), signal)
    }

    /** Starts the most urgent work there is room for. */
    #pump(): void {
        const latest = this.#latest
        if (!this.#isConnected || latest === undefined) return
        const isSerial = this.#isLocal || this.#showsPdf || this.#needsPdf
        if (this.#jobs.size >= (isSerial ? 1 : MAX_REMOTE_JOBS)) return
        const isNew =
            latest !== this.#shown &&
            latest !== this.#failed &&
            ![...this.#jobs].some(({ revision }) => revision === latest)
        if (isNew) {
            if (this.#delay !== undefined) return
            this.#start(latest, undefined, this.#visiblePages())
            this.#pump()
            return
        }
        const document = this.#document
        if (document === undefined || this.#shown === undefined) return
        const waiting = [...this.#loads].filter(
            (load) => load.document === document && load.job === undefined,
        )
        const visible = waiting.filter(({ isBackground }) => !isBackground)
        if (visible.length > 0) {
            const range = pagesAround(visible.map(({ index }) => index))
            const job = this.#start(this.#shown, document, range)
            for (const load of visible) load.job = job
            return
        }
        if (this.#jobs.size > 0) return
        if (this.#isCoarse()) {
            this.#start(this.#shown, document, this.#visiblePages())
        } else if (waiting.length > 0) {
            const first = Math.min(...waiting.map(({ index }) => index))
            const range = { first, count: BACKGROUND_PAGES }
            const job = this.#start(this.#shown, document, range)
            for (const load of waiting)
                if (load.index < first + BACKGROUND_PAGES) load.job = job
        }
    }

    #visiblePages(): PageRange {
        // Part of a document that needs its PDF could be drawn.
        if (this.#showsPdf) return EVERY_PAGE
        return this.#views.size === 0
            ? FIRST_PAGES
            : pagesAround([...this.#views].map(({ index }) => index))
    }

    #rasterScale(): number {
        if (this.#views.size === 0) return DEFAULT_RASTER_SCALE
        const scale = Math.max(
            ...[...this.#views].map(
                (view) => view.scale * detailOf(view.scale),
            ),
        )
        return (
            RASTER_SCALES.find((step) => step >= scale) ??
            Math.max(...RASTER_SCALES)
        )
    }

    #visibleContent(): PreviewPage[] {
        const pages = [...this.#views].map(({ index }) =>
            this.#document?.page(index),
        )
        return pages.filter((page) => page !== undefined)
    }

    /** Whether a visible letterhead has fewer pixels than its canvas. */
    #isCoarse(): boolean {
        const scale = this.#rasterScale()
        return this.#visibleContent().some(
            (page) => letterheadScale(page) < scale,
        )
    }

    #stopUnused(job: Job<Input> | undefined): void {
        if (job === undefined) return
        if (![...this.#loads].some((load) => load.job === job))
            job.controller.abort()
    }

    /** The job counts at once; its request follows on its own. */
    #start(
        revision: Revision<Input>,
        document: LiveDocument | undefined,
        range: PageRange,
    ): Job<Input> {
        const current = this.#document?.pages.values() ?? []
        const job: Job<Input> = {
            revision,
            document,
            range,
            known: knownContent(this.cache, current),
            scale: this.#rasterScale(),
            controller: new AbortController(),
        }
        this.#jobs.add(job)
        void this.#complete(job)
        return job
    }

    async #complete(job: Job<Input>): Promise<void> {
        const { signal } = job.controller
        try {
            const request = this.#needsPdf
                ? pdfRequest()
                : pagesRequest(job.range, job.scale, job.known)
            const { input } = job.revision
            await this.#receive(job, await this.#render(input, request, signal))
        } catch (error) {
            if (!signal.aborted) this.#fail(job, error)
        } finally {
            this.#jobs.delete(job)
            this.#pump()
        }
    }

    #fail(job: Job<Input>, error: unknown): void {
        if (job.document === undefined) {
            // An older input may fail while the newest one is on its way.
            if (job.revision !== this.#latest) return
            this.#failed = job.revision
            this.#failures++
            this.#options.onError(error)
            return
        }
        this.#pause = {
            document: job.document,
            error,
            until: performance.now() + BACKGROUND_PAUSE_MS,
        }
        const loads = [...this.#loads].filter((load) => load.job === job)
        for (const load of loads) load.reject(error)
        if (loads.length > 0) return
        // Coarse letterheads stay as they are; do not ask again and again.
        for (const page of this.#visibleContent())
            settleLetterheads(page, job.scale)
        this.#options.onError(error)
    }

    async #receive(
        job: Job<Input>,
        bytes: Uint8Array<ArrayBuffer>,
    ): Promise<void> {
        const { signal } = job.controller
        if (isPdf(bytes)) {
            this.#show(job, undefined)
            this.#options.onChange({ kind: 'pdf', pdf: pdfBlob(bytes) })
            return
        }
        const version = listVersion(bytes)
        if (version === undefined)
            throw new Error('render did not return the bytes of renderPreview')
        const list =
            version === PREVIEW_VERSION
                ? await this.#decode(job, bytes)
                : undefined
        throwIfAborted(signal)
        if (list === undefined) {
            this.#needsPdf = true
            const { input } = job.revision
            const pdf = await this.#render(input, pdfRequest(), signal)
            if (!isPdf(pdf))
                throw new Error('the preview and its engine do not match')
            await this.#receive(job, pdf)
            return
        }
        const { document } = job
        if (document !== undefined && sameSizes(document.sizes, list.sizes)) {
            if (document === this.#document) this.#addPages(job, document, list)
            return
        }
        const last = this.#document?.sizes
        const next = new LiveDocument(
            this,
            job.revision.input,
            last !== undefined && sameSizes(last, list.sizes)
                ? last
                : list.sizes,
            list.outline.items,
            list.pages,
        )
        this.#show(job, next)
        this.#options.onChange({ kind: 'pages', document: next })
    }

    /** `undefined` for a letterhead that only the PDF shows. */
    async #decode(
        { known, scale }: Job<Input>,
        bytes: Uint8Array<ArrayBuffer>,
    ): Promise<DrawList | undefined> {
        const list = await decodeDrawList(bytes, known, this.cache)
        this.cache.trimFaces()
        try {
            const assetBaseUrl = this.#options.assetBaseUrl?.()
            await drawLetterheads(list.pages.values(), scale, assetBaseUrl)
        } catch {
            return undefined
        }
        for (const page of list.pages.values()) settleLetterheads(page, scale)
        return list
    }

    #show(job: Job<Input>, document: LiveDocument | undefined): void {
        this.#shown = job.revision
        this.#document = document
        this.#showsPdf = document === undefined
        this.#failures = 0
        for (const other of this.#jobs) {
            if (other === job || other.revision.id > job.revision.id) continue
            this.#jobs.delete(other)
            other.controller.abort()
        }
    }

    #addPages(
        job: Job<Input>,
        document: LiveDocument,
        { pages }: DrawList,
    ): void {
        document.remember(pages)
        const visible = new Set([...this.#views].map(({ index }) => index))
        const loads = [...this.#loads].filter((load) => load.job === job)
        const isBackground = loads.some((load) => load.isBackground)
        for (const [index, page] of pages)
            if (!isBackground || visible.has(index))
                document.pages.set(index, page)
        for (const index of document.pages.keys()) {
            if (document.pages.size <= MAX_KEPT_PAGES) break
            if (!visible.has(index)) document.pages.delete(index)
        }
        for (const load of loads) {
            const page = pages.get(load.index)
            if (page === undefined)
                load.reject(
                    new Error(`the preview left out page ${load.index + 1}`),
                )
            else load.resolve(page)
        }
        // Letterheads can have more pixels now.
        for (const view of this.#views) {
            const page = pages.get(view.index)
            if (page !== undefined)
                this.#paint(view, page, document.getPageSize(view.index))
        }
    }
}
