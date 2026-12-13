import { abortedError, throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type { PdfPageFrame, PdfViewerDocument } from './Types/viewer.ts'

interface PageRenderer {
    render(index: number, scale: number): Promise<PdfPageFrame>
    interrupt(): void
    close(): void
}

interface PageJob {
    index: number
    scale: number
    key: string
    background: boolean
    resolve(frame: PdfPageFrame): void
    reject(reason: unknown): void
    cleanup(): void
}

const copy = (frame: PdfPageFrame): PdfPageFrame => ({
    ...frame,
    rgba: frame.rgba.slice(),
})

/** LRU by raster bytes and entry count, including very small thumbnails. */
class PageCache {
    readonly #frames = new Map<string, PdfPageFrame>()
    #bytes = 0

    constructor(private readonly limit: number) {}

    read(key: string): PdfPageFrame | undefined {
        const frame = this.#frames.get(key)
        if (!frame) return undefined
        this.#frames.delete(key)
        this.#frames.set(key, frame)
        return copy(frame)
    }

    store(key: string, frame: PdfPageFrame): void {
        const size = frame.rgba.byteLength
        if (size > this.limit) return
        for (const [oldest, stored] of this.#frames) {
            if (this.#bytes + size <= this.limit && this.#frames.size < 32)
                break
            this.#frames.delete(oldest)
            this.#bytes -= stored.rgba.byteLength
        }
        this.#frames.set(key, copy(frame))
        this.#bytes += size
    }

    clear(): void {
        this.#frames.clear()
        this.#bytes = 0
    }
}

export function createDocument(
    renderer: PageRenderer,
    sizes: Float64Array,
    cacheBytes: number,
): PdfViewerDocument {
    const cache = new PageCache(cacheBytes)
    const waiting: PageJob[] = []
    let active: { job: PageJob } | undefined
    let closed = false
    const pageCount = sizes.length / 2

    const checkPage = (index: number): void => {
        if (closed)
            throw new RentnerPdfError('ENGINE_CLOSED', 'PDF viewer is closed')
        if (!Number.isInteger(index) || index < 0 || index >= pageCount)
            throw new RangeError('PDF page index is out of range')
    }

    const run = async (job: PageJob): Promise<void> => {
        const attempt = { job }
        active = attempt
        try {
            const frame = await renderer.render(job.index, job.scale)
            if (active !== attempt) return
            cache.store(job.key, frame)
            job.resolve(frame)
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
        while (waiting.length) {
            const visible = waiting.findIndex((job) => !job.background)
            const [next] = waiting.splice(Math.max(0, visible), 1)
            if (!next) return
            const cached = cache.read(next.key)
            if (!cached) {
                void run(next)
                return
            }
            next.cleanup()
            next.resolve(cached)
        }
    }

    return {
        pageCount,
        getPageSize(index) {
            checkPage(index)
            return { width: sizes[index * 2]!, height: sizes[index * 2 + 1]! }
        },
        async renderPage(
            index,
            { scale = 1, signal, priority = 'visible' } = {},
        ) {
            checkPage(index)
            throwIfAborted(signal)
            if (!Number.isFinite(scale) || scale <= 0)
                throw new RangeError(
                    'PDF page scale must be positive and finite',
                )
            const key = `${index}@${scale}`
            const cached = cache.read(key)
            if (cached) return cached
            return new Promise<PdfPageFrame>((resolve, reject) => {
                const abort = (): void => {
                    if (active?.job === job) {
                        active = undefined
                        renderer.interrupt()
                        // A terminated worker may never answer the old request.
                        if (waiting.length) queueMicrotask(pump)
                    } else {
                        const position = waiting.indexOf(job)
                        if (position !== -1) waiting.splice(position, 1)
                    }
                    reject(abortedError(signal?.reason))
                }
                const job: PageJob = {
                    index,
                    scale,
                    key,
                    background: priority === 'background',
                    resolve,
                    reject,
                    cleanup: () => signal?.removeEventListener('abort', abort),
                }
                signal?.addEventListener('abort', abort, { once: true })
                waiting.push(job)
                // Yield an in-flight prefetch to a different visible page.
                // Retry it later unless its own signal has since been aborted.
                if (
                    !job.background &&
                    active?.job.background &&
                    active.job.key !== key
                ) {
                    waiting.unshift(active.job)
                    active = undefined
                    renderer.interrupt()
                }
                // Coalesce a batch of requests before choosing the first visible page.
                if (!active) queueMicrotask(pump)
            })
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
            cache.clear()
        },
    }
}
