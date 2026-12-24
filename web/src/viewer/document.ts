import { abortedError, throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { fontBytes } from '../engine/fonts.ts'
import type { XmlInvoiceReadLimits } from '../invoice/Types/xml-invoice-reader.ts'
import { encodeAnnotations } from './annotations.ts'
import { mergeFile } from './blobs.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
    ViewerFileRequest,
    ViewerLayoutInput,
} from './Types/protocol.ts'
import type {
    PdfInvoiceFile,
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
    PdfPageOptions,
    PdfViewerDocument,
    RenderPageOptions,
} from './Types/viewer.ts'

export const renderPageView = Symbol('rentnerpdf.renderPageView')

/** Paints a page on a canvas of the viewer; `false` without a context. */
export const paintPageView = Symbol('rentnerpdf.paintPageView')

/** Closes a document that a newer one replaces, after its exports. */
export const retireDocument = Symbol('rentnerpdf.retireDocument')

/** Loads what saves annotations, once there are some. */
export const prepareWriter = Symbol('rentnerpdf.prepareWriter')

/** How the invoice tab reads the XML of the document. */
export const invoiceReader = Symbol('rentnerpdf.invoiceReader')

/** How the invoice of an XML source becomes a PDF. */
export const layoutWriter = Symbol('rentnerpdf.layoutWriter')

export interface InternalRenderOptions extends RenderPageOptions {
    readonly kind?: PdfPageKind
}

interface RenderPageView {
    (
        index: number,
        options?: RenderPageOptions & { readonly kind?: 'transparent' },
    ): Promise<PdfPageFrame>
    /** The document closes the bitmap, so draw it before the next task. */
    (
        index: number,
        options: InternalRenderOptions,
    ): Promise<PdfPageFrame | PdfPageBitmap>
}

/**
 * The page reads and validates invoice XML with the viewer's copy of the
 * reader. A page that cannot instantiate it lets the document's worker do
 * so instead.
 */
export interface ViewerInvoiceReader {
    /** The viewer's copy of `rentnerpdf_invoice.wasm`. */
    readonly wasm: URL
    /**
     * The JSON of the reading in the worker, in turn with its other work;
     * with `validate`, that of the validation.
     */
    readonly read: (
        xml: Uint8Array | string,
        limits: XmlInvoiceReadLimits,
        options?: {
            readonly signal?: AbortSignal
            readonly validate?: boolean
        },
    ) => Promise<string>
}

/**
 * The PDF of a layout from a worker that loads the PDF writer and the fonts
 * for it alone, so the page never loads the PDF engine.
 */
export type ViewerLayoutWriter = (
    layout: ViewerLayoutInput,
    options?: { readonly signal?: AbortSignal },
) => Promise<Blob>

/** What the invoice tab reads: a document, or the XML of a source. */
export type ViewerInvoiceDocument = Pick<
    PdfViewerDocument,
    'getInvoiceFile'
> & {
    readonly [invoiceReader]?: ViewerInvoiceReader
    /** Only an XML source offers its invoice as a PDF. */
    readonly [layoutWriter]?: ViewerLayoutWriter
}

/** The XML that a source of the viewer holds instead of a PDF. */
export interface ViewerXmlFile {
    readonly xml: Blob
    readonly reader: ViewerInvoiceReader
    readonly write: ViewerLayoutWriter
}

/** The XML of a source for the invoice tab, saved under `name`. */
export const xmlInvoiceDocument = (
    { xml, reader, write }: ViewerXmlFile,
    name: string,
): ViewerInvoiceDocument => ({
    getInvoiceFile: async () => ({ name, xml }),
    [invoiceReader]: reader,
    [layoutWriter]: write,
})

export type InternalViewerDocument = PdfViewerDocument & {
    readonly [renderPageView]?: RenderPageView
    readonly [paintPageView]?: (
        surface: object,
        index: number,
        options: RenderPageOptions,
    ) => Promise<boolean>
    readonly [retireDocument]?: () => void
    readonly [prepareWriter]?: () => void
    readonly [invoiceReader]?: ViewerInvoiceReader
}

interface PageRenderer {
    render(
        index: number,
        scale: number,
        kind?: PdfPageKind,
    ): Promise<PdfPageFrame | PdfPageBitmap>
    content(index: number): Promise<PdfPageContent>
    readonly encrypted: boolean
    outline(): Promise<readonly PdfOutlineItem[]>
    invoice(): Promise<PdfInvoiceFile | undefined>
    readInvoice(
        xml: Uint8Array | string,
        limits: XmlInvoiceReadLimits,
        validate?: boolean,
    ): Promise<string>
    file(request: ViewerFileRequest): Promise<Blob>
    prepareWriter(): void
    interrupt(): void
    close(): void
}

type Waiter<T> = readonly [
    background: boolean,
    readOnly: boolean,
    resolve: (value: T) => void,
    reject: (reason: unknown) => void,
    cleanup: () => void,
]

type Cache<T> = readonly [
    read: (key: string, readOnly?: boolean) => T | undefined,
    store: (key: string, value: T, bytes: number) => boolean,
    clear: () => void,
]

type PageJob = [
    key: string,
    background: boolean,
    waiters: Waiter<unknown>[],
    execute: () => Promise<() => void>,
    rejectAll: (reason: unknown) => void,
    isPage: boolean,
]

/**
 * How many milliseconds a job may take before other work stops it. A new
 * worker, which has to open the document again, takes at least as long.
 */
const grace = 25

const freeze = Object.freeze
const freezeList = <T>(items: readonly T[]): readonly T[] => {
    for (const item of items) freeze(item)
    return freeze(items)
}
// Only the viewer gets bitmaps, and it shares those of the cache.
const copy = <T extends PdfPageFrame | PdfPageBitmap>(frame: T): T =>
    'rgba' in frame ? { ...frame, rgba: frame.rgba.slice() } : frame

/** Closes a bitmap once all who have just received it have drawn it. */
function release(value: object | PdfPageBitmap): void {
    if ('bitmap' in value) setTimeout(() => value.bitmap.close())
}

function freezeOutline(
    items: readonly PdfOutlineItem[],
): readonly PdfOutlineItem[] {
    for (const item of items) {
        freezeOutline(item.children)
        freeze(item)
    }
    return freeze(items)
}

// Text can be shared across zoom levels, selection and search. Keep the
// cached result immutable even when accessed via the public canvas API.
function freezeContent(content: PdfPageContent): PdfPageContent {
    freezeList(content.text)
    freezeList(content.links)
    for (const field of content.fields) {
        if (field.options) freezeList(field.options)
        freeze(field)
    }
    freeze(content.fields)
    if (content.comments) freezeList(content.comments)
    return freeze(content)
}

function contentSize(content: PdfPageContent): number {
    let size = 64 + (content.text.length + content.links.length) * 128
    for (const run of content.text) size += 2 * run.text.length
    for (const link of content.links)
        if ('href' in link) size += 2 * link.href.length
    for (const comment of content.comments ?? [])
        size += 128 + 2 * comment.text.length
    for (const field of content.fields) {
        size +=
            256 +
            2 *
                (field.name.length +
                    field.value.length +
                    (field.label?.length ?? 0) +
                    (field.exportValue?.length ?? 0))
        for (const item of field.options ?? [])
            size += 64 + 2 * (item.label.length + item.value.length)
    }
    return size
}

/**
 * LRU bounded by both bytes and entry count, including empty pages. Every
 * value takes at least a byte, and a job stores only what it has not found.
 */
function createCache<T extends object>(
    limit: number,
    maxEntries: number,
    clone?: (value: T) => T,
): Cache<T> {
    const entries = new Map<string, readonly [T, number]>()
    let bytes = 0
    const remove = (key: string, [value, size]: readonly [T, number]) => {
        entries.delete(key)
        bytes -= size
        release(value)
    }
    return [
        (key, readOnly = false) => {
            const entry = entries.get(key)
            if (!entry) return undefined
            entries.delete(key)
            entries.set(key, entry)
            return readOnly || !clone ? entry[0] : clone(entry[0])
        },
        (key, value, size) => {
            if (size > limit) {
                release(value)
                return false
            }
            for (const oldest of entries) {
                if (bytes + size <= limit && entries.size < maxEntries) break
                remove(...oldest)
            }
            entries.set(key, [value, size])
            bytes += size
            return true
        },
        () => {
            for (const entry of entries) remove(...entry)
        },
    ]
}

export function createDocument(
    renderer: PageRenderer,
    sizes: Float64Array,
    cacheBytes: number,
    invoiceWasm: URL,
): PdfViewerDocument {
    const frames = createCache<PdfPageFrame | PdfPageBitmap>(
        cacheBytes,
        128,
        copy,
    )
    const content = createCache<PdfPageContent>(
        Math.min(cacheBytes, 8 * 1024 * 1024),
        1024,
    )
    const outline = createCache<readonly PdfOutlineItem[]>(1, 1)
    const waiting: PageJob[] = []
    const inFlight = new Map<string, PageJob>()
    let activeJob: PageJob | undefined
    let activeToken = 0
    let activeSince = 0
    let nextToken = 0
    // How long the last page took in a worker that had the document open.
    let pageTime = 0
    let isWarm = false
    let closed = false
    let exports = 0
    let isRetired = false
    const pageCount = sizes.length / 2

    const checkOpen = (): void => {
        if (closed)
            throw new RentnerPdfError('ENGINE_CLOSED', 'PDF viewer is closed')
    }
    const checkPage = (index: number): void => {
        checkOpen()
        if (!Number.isInteger(index) || index < 0 || index >= pageCount)
            throw new RangeError('PDF page index is out of range')
    }

    const run = async (job: PageJob): Promise<void> => {
        const token = ++nextToken
        activeJob = job
        activeToken = token
        activeSince = performance.now()
        try {
            const commit = await job[3]()
            if (activeToken === token) {
                if (job[0]) inFlight.delete(job[0])
                activeJob = undefined
                commit()
            }
        } catch (error) {
            if (activeToken === token) {
                if (job[0]) inFlight.delete(job[0])
                activeJob = undefined
                job[4](error)
            }
        } finally {
            pump()
        }
    }

    function pump(): void {
        if (closed || activeJob) return
        const visible = waiting.findIndex((job) => !job[1])
        const [next] = waiting.splice(Math.max(0, visible), 1)
        if (next) void run(next)
    }

    // The active job is in the way of a visible page, or nobody waits for it
    // any more. Most jobs end sooner than a new worker starts, so stop only
    // one that takes longer. Pages of a document take about the same time.
    function yieldWorker(job: PageJob): void {
        const token = activeToken
        const stop = () => {
            if (activeJob !== job || activeToken !== token || !job[1]) return
            if (!job[2].length) {
                if (job[0]) inFlight.delete(job[0])
            } else if (waiting.some(([, background]) => !background))
                waiting.unshift(job)
            else return
            activeJob = undefined
            activeToken++
            isWarm = false
            renderer.interrupt()
            queueMicrotask(pump)
        }
        const rest = activeSince + grace - performance.now()
        if (rest <= 0 || (job[5] && pageTime > grace)) stop()
        else setTimeout(stop, rest)
    }

    // One worker owns the document. Serialize extraction, rasterization and
    // export, coalescing duplicate in-flight work and letting visible pages
    // preempt background search.
    function schedule<T>(
        key: string,
        { signal, priority }: PdfPageOptions,
        work: () => Promise<T>,
        cache?: Cache<T>,
        cost?: (value: T) => number,
        clone?: (value: T) => T,
        readOnly = false,
    ): Promise<T> {
        throwIfAborted(signal)
        const hit = cache?.[0](key, readOnly)
        if (hit !== undefined) return Promise.resolve(hit)
        const background = priority === 'background'

        return new Promise<T>((resolve, reject) => {
            let job = key ? inFlight.get(key) : undefined
            const created = !job
            if (!job) {
                const waiters: Waiter<T>[] = []
                const settle = (value: T, stored: boolean) => {
                    let claimed =
                        clone && (stored || waiters.some((waiter) => waiter[1]))
                    for (const [, ro, res, , cleanup] of waiters.splice(0)) {
                        cleanup()
                        if (!clone || ro) res(value)
                        else if (claimed) res(clone(value))
                        else {
                            claimed = true
                            res(value)
                        }
                    }
                }
                job = [
                    key,
                    background,
                    waiters as Waiter<unknown>[],
                    async () => {
                        const cached = cache?.[0](key, true)
                        if (cached !== undefined)
                            return () => settle(cached, true)
                        const value = await work()
                        return () =>
                            settle(
                                value,
                                Boolean(
                                    cache &&
                                    cost &&
                                    cache[1](key, value, cost(value)),
                                ),
                            )
                    },
                    (reason) => {
                        for (const [, , , rej, cleanup] of waiters.splice(0)) {
                            cleanup()
                            rej(reason)
                        }
                    },
                    cache === (frames as unknown),
                ]
                if (key) inFlight.set(key, job)
                waiting.push(job)
            } else if (!background) {
                job[1] = false
            }

            const target = job
            const abort = (): void => {
                const index = target[2].indexOf(waiter)
                if (index === -1) return
                target[2].splice(index, 1)
                // A job that nobody waits for is background work as well. A
                // new request for the same page can still take it over.
                target[1] = target[2].every((item) => item[0])
                if (!target[2].length) {
                    if (activeJob === target) yieldWorker(target)
                    else {
                        if (target[0]) inFlight.delete(target[0])
                        const pos = waiting.indexOf(target)
                        if (pos !== -1) waiting.splice(pos, 1)
                    }
                }
                reject(abortedError(signal?.reason))
            }
            const waiter: Waiter<unknown> = [
                background,
                readOnly,
                resolve as (value: unknown) => void,
                reject,
                () => signal?.removeEventListener('abort', abort),
            ]
            signal?.addEventListener('abort', abort, { once: true })
            target[2].push(waiter)
            if (!activeJob) {
                if (created) queueMicrotask(pump)
            } else if (!target[1] && activeJob[1] && activeJob !== target)
                yieldWorker(activeJob)
        })
    }

    const render = async (
        index: number,
        options: InternalRenderOptions = {},
        readOnly = false,
    ) => {
        checkPage(index)
        const { scale = 1, kind } = options
        if (!Number.isFinite(scale) || scale <= 0)
            throw new RangeError('PDF page scale must be positive and finite')
        return schedule(
            index + '@' + scale + kind,
            options,
            async () => {
                const started = performance.now()
                const frame = await renderer.render(index, scale, kind)
                if (isWarm) pageTime = performance.now() - started
                isWarm = true
                return frame
            },
            frames,
            (frame) => frame.width * frame.height * 4,
            copy,
            readOnly,
        )
    }

    const doc: InternalViewerDocument = {
        pageCount,
        isEncrypted: renderer.encrypted,
        async getOutline(options = {}) {
            checkOpen()
            return schedule(
                'outline',
                options,
                async () => freezeOutline(await renderer.outline()),
                outline,
                () => 1,
            )
        },
        async getInvoiceFile(options = {}) {
            checkOpen()
            return schedule('invoice', options, () => renderer.invoice())
        },
        [invoiceReader]: {
            wasm: invoiceWasm,
            async read(xml, limits, options = {}) {
                checkOpen()
                return schedule('', options, () =>
                    renderer.readInvoice(xml, limits, options.validate),
                )
            },
        },
        getPageSize(index) {
            checkPage(index)
            return { width: sizes[index * 2]!, height: sizes[index * 2 + 1]! }
        },
        async getPageContent(index, options = {}) {
            checkPage(index)
            return schedule(
                'content:' + index,
                options,
                async () => freezeContent(await renderer.content(index)),
                content,
                contentSize,
                undefined,
                true,
            )
        },
        async getPdfBlob(options = {}) {
            checkOpen()
            const values = options.formValues && { ...options.formValues }
            const fonts = options.formFonts?.map(
                (font, index) =>
                    new Blob([
                        arrayBufferBytes(
                            fontBytes(font, `formFonts[${index}]`),
                        ),
                    ]),
            )
            const pages = options.pages && [...options.pages]
            const before = options.before?.map(mergeFile)
            const after = options.after?.map(mergeFile)
            const parts =
                pages || before?.length || after?.length
                    ? { pages, before, after }
                    : undefined
            const annotations = encodeAnnotations(
                options.annotations ?? [],
                checkPage,
            )
            exports++
            try {
                return await schedule('', options, () =>
                    renderer.file({ values, fonts, annotations, parts }),
                )
            } finally {
                exports--
                if (isRetired && exports === 0) doc.close()
            }
        },
        renderPage: (index, options) =>
            render(index, options) as Promise<PdfPageFrame>,
        [renderPageView]: ((index, options) =>
            render(index, options, true)) as RenderPageView,
        [retireDocument]() {
            isRetired = true
            if (exports === 0) doc.close()
        },
        [prepareWriter]() {
            if (!closed) renderer.prepareWriter()
        },
        close() {
            if (closed) return
            closed = true
            if (activeJob) waiting.push(activeJob)
            activeJob = undefined
            activeToken++
            inFlight.clear()
            renderer.close()
            for (const job of waiting) job[4](abortedError(undefined))
            waiting.length = 0
            frames[2]()
            content[2]()
            outline[2]()
        },
    }
    return doc
}
