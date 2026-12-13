import { abortedError, throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type {
    PdfPageContent,
    PdfFormValues,
    PdfOutlineItem,
    PdfPageFrame,
    PdfPageOptions,
    PdfViewerDocument,
} from './Types/viewer.ts'

interface PageRenderer {
    render(index: number, scale: number): Promise<PdfPageFrame>
    content(index: number): Promise<PdfPageContent>
    readonly encrypted: boolean
    outline(): Promise<readonly PdfOutlineItem[]>
    file(values?: PdfFormValues): Promise<Blob>
    interrupt(): void
    close(): void
}

interface PageJob {
    key: string
    background: boolean
    execute(): Promise<() => void>
    reject(reason: unknown): void
    cleanup(): void
}

const copy = (frame: PdfPageFrame): PdfPageFrame => ({
    ...frame,
    rgba: frame.rgba.slice(),
})

// Text can be shared across zoom levels, selection and search. Keep the
// cached result immutable even when accessed via the public canvas API.
function freezeContent(content: PdfPageContent): PdfPageContent {
    for (const run of content.text) Object.freeze(run)
    for (const link of content.links) Object.freeze(link)
    for (const field of content.fields) {
        if (field.options) {
            for (const option of field.options) Object.freeze(option)
            Object.freeze(field.options)
        }
        Object.freeze(field)
    }
    Object.freeze(content.fields)
    Object.freeze(content.text)
    Object.freeze(content.links)
    return Object.freeze(content)
}

function contentSize(content: PdfPageContent): number {
    let size = (content.text.length + content.links.length) * 128
    for (const run of content.text) size += 2 * run.text.length
    for (const link of content.links)
        if ('href' in link) size += 2 * link.href.length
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

/** LRU bounded by both bytes and entry count, including empty pages. */
class PageCache<T> {
    readonly #entries = new Map<string, { value: T; bytes: number }>()
    #bytes = 0

    constructor(
        private readonly limit: number,
        private readonly clone: (value: T) => T,
    ) {}

    read(key: string): T | undefined {
        const entry = this.#entries.get(key)
        if (!entry) return undefined
        this.#entries.delete(key)
        this.#entries.set(key, entry)
        return this.clone(entry.value)
    }

    store(key: string, value: T, bytes: number): void {
        if (bytes > this.limit || !this.limit) return
        for (const [oldest, stored] of this.#entries) {
            if (this.#bytes + bytes <= this.limit && this.#entries.size < 32)
                break
            this.#entries.delete(oldest)
            this.#bytes -= stored.bytes
        }
        this.#entries.set(key, { value: this.clone(value), bytes })
        this.#bytes += bytes
    }

    clear(): void {
        this.#entries.clear()
        this.#bytes = 0
    }
}

export function createDocument(
    renderer: PageRenderer,
    sizes: Float64Array,
    cacheBytes: number,
): PdfViewerDocument {
    const frames = new PageCache<PdfPageFrame>(cacheBytes, copy)
    const content = new PageCache<PdfPageContent>(
        Math.min(cacheBytes, 8 * 1024 * 1024),
        (value) => value,
    )
    const waiting: PageJob[] = []
    let active: { job: PageJob } | undefined
    let closed = false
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
        const attempt = { job }
        active = attempt
        try {
            const commit = await job.execute()
            if (active === attempt) commit()
        } catch (error) {
            if (active === attempt) job.reject(error)
        } finally {
            if (active === attempt) {
                job.cleanup()
                active = undefined
            }
            pump()
        }
    }

    function pump(): void {
        if (closed || active) return
        const visible = waiting.findIndex((job) => !job.background)
        const [next] = waiting.splice(Math.max(0, visible), 1)
        if (next) void run(next)
    }

    // One worker owns the document. Serialize extraction, rasterization and
    // export, allowing a visible page to interrupt a background search.
    function schedule<T>(
        key: string,
        { signal, priority }: PdfPageOptions,
        work: () => Promise<T>,
        cache?: PageCache<T>,
        cost?: (value: T) => number,
    ): Promise<T> {
        throwIfAborted(signal)
        const hit = cache?.read(key)
        if (hit !== undefined) return Promise.resolve(hit)
        return new Promise<T>((resolve, reject) => {
            const abort = (): void => {
                if (active?.job === job) {
                    active = undefined
                    renderer.interrupt()
                    if (waiting.length) queueMicrotask(pump)
                } else {
                    const position = waiting.indexOf(job)
                    if (position !== -1) waiting.splice(position, 1)
                }
                reject(abortedError(signal?.reason))
            }
            const job: PageJob = {
                key,
                background: priority === 'background',
                async execute() {
                    const cached = cache?.read(key)
                    if (cached !== undefined) return () => resolve(cached)
                    const value = await work()
                    return () => {
                        if (cache && cost) cache.store(key, value, cost(value))
                        resolve(value)
                    }
                },
                reject,
                cleanup: () => signal?.removeEventListener('abort', abort),
            }
            signal?.addEventListener('abort', abort, { once: true })
            waiting.push(job)
            if (
                !job.background &&
                active?.job.background &&
                active.job.key !== key
            ) {
                waiting.unshift(active.job)
                active = undefined
                renderer.interrupt()
            }
            if (!active) queueMicrotask(pump)
        })
    }

    return {
        pageCount,
        isEncrypted: renderer.encrypted,
        async getOutline(options = {}) {
            checkOpen()
            return schedule('outline', options, () => renderer.outline())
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
            )
        },
        async getPdfBlob(options = {}) {
            checkOpen()
            const values = options.formValues && { ...options.formValues }
            return schedule('export', options, () => renderer.file(values))
        },
        async renderPage(index, options = {}) {
            checkPage(index)
            const { scale = 1 } = options
            if (!Number.isFinite(scale) || scale <= 0)
                throw new RangeError(
                    'PDF page scale must be positive and finite',
                )
            return schedule(
                index + '@' + scale,
                options,
                () => renderer.render(index, scale),
                frames,
                (frame) => frame.rgba.byteLength,
            )
        },
        close() {
            if (closed) return
            closed = true
            if (active) waiting.push(active.job)
            active = undefined
            renderer.close()
            for (const job of waiting) {
                job.cleanup()
                job.reject(abortedError(undefined))
            }
            waiting.length = 0
            frames.clear()
            content.clear()
        },
    }
}
