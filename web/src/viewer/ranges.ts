import { raceAbort, throwIfAborted } from '../engine/abort.ts'
import { concatBytes, utf8Encoder } from '../engine/bytes.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import {
    blockSize,
    headSize,
    lookAheadBytes,
    minTailSize,
    streamBlockSize,
    wholePdfBytes,
} from './limits.ts'
import { lookAhead } from './look-ahead.ts'
import type { LookAhead } from './Types/look-ahead.types.ts'
import type { ViewerPdf } from './Types/protocol.types.ts'

// One character per byte, so offsets in the text are offsets in the file.
const byteDecoder = /* @__PURE__ */ new TextDecoder('latin1')
/** The most entries of a cross-reference table, and the bytes they take. */
const maxEntries = 16384
const maxTableBytes = (maxEntries + 100) * 20
/** Parts that are closer than this come with one request. */
const nearbyBytes = 16 * 1024

type Bytes = Uint8Array<ArrayBuffer>
interface Span {
    start: number
    end: number
    /** Nothing around it is needed. */
    readonly isStream?: boolean
}
interface Entry extends Span {
    id: number
    generation: string
}
interface Chunk extends Span {
    parts: Blob[]
    blob: Blob
    /**
     * The bytes of `blob` while the file opens. Reading them from the Blob
     * takes a trip to another process of the browser each time.
     */
    bytes?: Bytes
}

export function contentRange(
    response: Response,
): { start: number; end: number; total: number } | undefined {
    const match = /^bytes (\d+)-(\d+)\/(\d+)$/i.exec(
        response.headers.get('content-range') ?? '',
    )
    if (
        !match ||
        response.status !== 206 ||
        response.headers.get('content-encoding')
    )
        return
    const [start, end, total] = [
        Number(match[1]),
        Number(match[2]) + 1,
        Number(match[3]),
    ]
    if (start < end && end <= total && Number.isSafeInteger(total))
        return { start, end, total }
}

export function version(response: Response): string | undefined {
    // Two revisions can share a Last-Modified second. Only combine partial
    // responses with the same strong entity tag (RFC 9110 §15.3.7.3).
    const tag = response.headers.get('etag')
    if (tag && /^"[\x21\x23-\x7e\x80-\xff]*"$/.test(tag))
        return response.url + '\n' + tag
}

async function bytesOf(chunk: Chunk): Promise<Bytes> {
    return (chunk.bytes ??= new Uint8Array(await chunk.blob.arrayBuffer()))
}

/** Where the last cross-reference table starts, by the end of the file. */
function tableOffset(tail: Bytes): number | undefined {
    const end = /startxref\s+(\d+)\s+%%EOF\s*$/.exec(
        byteDecoder.decode(tail.subarray(-1024)),
    )
    return end ? Number(end[1]) : undefined
}

// A conservative fast path for a single classic xref table at the end of
// the file. The native reader still resolves all page trees and resources.
// Complex revisions, encryption and compressed tables use the original file.
function directory({ start: from, end }: Span, bytes: Bytes, offset: number) {
    if (offset < from || offset >= end) return
    const table = byteDecoder.decode(bytes.subarray(offset - from))
    const header = /^xref\s+0\s+(\d+)\s+/.exec(table)
    const count = Number(header?.[1])
    if (!header || count < 2 || count > maxEntries) return
    const row = /(\d{10}) (\d{5}) ([nf])\s+/y
    row.lastIndex = header[0].length
    const entries: Entry[] = []
    const byId = new Map<number, Entry>()
    for (let id = 0; id < count; id++) {
        const match = row.exec(table)
        if (!match) return
        if (match[3] === 'f') continue
        const start = Number(match[1])
        if (!id || start < 8 || start >= offset) return
        const entry: Entry = { start, end: offset, id, generation: match[2]! }
        entries.push(entry)
        byId.set(id, entry)
    }
    const trailer = table.slice(row.lastIndex)
    if (
        !/^trailer\s*<</.test(trailer) ||
        /\/Encrypt|\/Prev|\/XRefStm|#|[^\t\n\r -~]/.test(trailer)
    )
        return
    const root = /\/Root\s+(\d+)\s+\d+\s+R\b/.exec(trailer)
    entries.sort((a, b) => a.start - b.start)
    if (!root || !entries[0] || entries[0].start > 1024) return
    for (let i = 1; i < entries.length; i++) {
        if (entries[i]!.start === entries[i - 1]!.start) return
        entries[i - 1]!.end = entries[i]!.start
    }
    return {
        entries,
        byId,
        count,
        trailer: trailer.slice(0, trailer.lastIndexOf('startxref')),
        root: Number(root[1]),
    }
}

type Directory = NonNullable<ReturnType<typeof directory>>
type Download = (
    response: Response,
    signal: AbortSignal | undefined,
    expected: number,
    onProgress?: (event: { readonly loaded: number }) => void,
) => Promise<Bytes[]>
type Progress = (loaded: number, total: number) => void

function length(spans: readonly Span[]): number {
    return spans.reduce((sum, { start, end }) => sum + end - start, 0)
}

// Retain only disjoint ranges of the original file. Each compact index is
// private to the renderer. Export always joins the original received bytes.
export class PdfRanges {
    readonly #url: string
    readonly #total: number
    readonly #validator: string
    readonly #read: Download
    readonly #progress: Progress
    readonly #chunks: Chunk[] = []
    readonly #controller = new AbortController()
    #index?: Directory
    #tail?: Promise<void>
    #rest?: Promise<void>
    #isOpening = true
    #loads = 0
    #loaded = 0
    #inflight = 0

    constructor(
        url: string,
        total: number,
        validator: string,
        read: Download,
        progress: Progress,
    ) {
        this.#url = url
        this.#total = total
        this.#validator = validator
        this.#read = read
        this.#progress = progress
    }

    get complete(): boolean {
        return this.#loaded === this.#total
    }

    #report(): void {
        this.#progress(
            Math.min(this.#loaded + this.#inflight, this.#total),
            this.#total,
        )
    }

    /** Requests the end of a large file while its start still arrives. */
    prepare(): void {
        if (this.#total <= 2 * headSize) return
        // About 3% of a file is its cross-reference table.
        const size = Math.max(
            minTailSize,
            Math.min(Math.ceil(this.#total / 32), headSize),
        )
        this.#tail ??= this.#receive(
            this.#total - size,
            this.#total,
            this.#controller.signal,
        )
        // `start()` reports the error, unless the start of the file fails too.
        this.#tail.catch(() => undefined)
    }

    /** What the engine needs to open the file and to draw its first page. */
    async start(
        head: Bytes[],
        signal: AbortSignal | undefined,
    ): Promise<ViewerPdf> {
        try {
            return await this.#open(head, signal)
        } finally {
            this.#isOpening = false
            for (const chunk of this.#chunks) chunk.bytes = undefined
        }
    }

    async #open(
        head: Bytes[],
        signal: AbortSignal | undefined,
    ): Promise<ViewerPdf> {
        this.#add(0, head)
        if (this.#total <= 2 * headSize) return this.#load(0, signal)
        this.prepare()
        await raceAbort(this.#tail!, signal)
        const offset = tableOffset(await bytesOf(this.#chunks.at(-1)!))
        const { start } = this.#chunks.at(-1)!
        // The table of a file with many objects starts before its last part.
        if (
            offset !== undefined &&
            offset < start &&
            offset >= this.#total - maxTableBytes
        )
            await this.#fetch(this.#gaps(offset, start), signal)
        const tail = this.#chunks.at(-1)!
        this.#index =
            offset === undefined
                ? undefined
                : directory(tail, await bytesOf(tail), offset)
        if (!this.#index) return this.#load(0, signal)
        await this.#lookAhead(this.#index, signal)
        throwIfAborted(signal)
        return this.#file()
    }

    /**
     * Loads the rest of a small file, so that its other pages need no further
     * request. A failure stays silent: `load()` asks again and reports it.
     */
    finish(): void {
        if (this.complete || this.#total > wholePdfBytes) return
        this.#rest ??= this.#fetch(
            this.#gaps(0, this.#total),
            this.#controller.signal,
        )
            .catch(() => undefined)
            .finally(() => {
                this.#rest = undefined
            })
    }

    /** Whether the file has the object `id`. */
    has(id: number): boolean {
        return this.#index?.byId.has(id) === true
    }

    /** Stops what loads ahead of the engine. */
    close(): void {
        this.#controller.abort()
    }

    // The engine asks for one missing object at a time, and each one takes a
    // round trip. Follow the page tree and the first page instead, and request
    // everything that is missing at once.
    async #lookAhead(
        { byId, root }: Directory,
        signal: AbortSignal | undefined,
    ): Promise<void> {
        const seen = new Set<number>()
        let budget = lookAheadBytes
        let pending: LookAhead[] = [{ id: root, kind: 'catalog' }]
        while (pending.length > 0) {
            // eslint-disable-next-line no-await-in-loop -- The objects that arrived name the next ones.
            const chunks = await Promise.all(
                this.#chunks.map(async (chunk) => ({
                    start: chunk.start,
                    end: chunk.end,
                    bytes: await bytesOf(chunk),
                })),
            )
            throwIfAborted(signal)
            const missing: (LookAhead & Span)[] = []
            for (const item of pending) {
                const span = byId.get(item.id)
                if (!span) continue
                const chunk = chunks.find(
                    ({ start, end }) => start <= span.start && end >= span.end,
                )
                if (!chunk) {
                    missing.push({ ...item, start: span.start, end: span.end })
                    continue
                }
                const [text = ''] = byteDecoder
                    .decode(
                        chunk.bytes.subarray(
                            span.start - chunk.start,
                            span.end - chunk.start,
                        ),
                    )
                    .split('stream', 1)
                // The list grows while it is read: what is already here names
                // more objects without another request.
                for (const next of lookAhead(item.kind, text))
                    if (!seen.has(next.id)) {
                        seen.add(next.id)
                        pending.push(next)
                    }
            }
            const nodes = missing.filter(
                ({ kind }) => kind !== 'content' && kind !== 'below',
            )
            const tree = this.#missing(nodes, headSize)
            // Pages all over the file: the engine needs most of it to open.
            if (
                tree.length > 0 &&
                length(tree) >= (this.#total - this.#loaded) / 2
            ) {
                // eslint-disable-next-line no-await-in-loop -- Ends the loop.
                await this.#fetch(this.#gaps(0, this.#total), signal)
                return
            }
            let wanted = missing.filter((item) => {
                if (nodes.includes(item)) return true
                const bytes = length(this.#missing([item], headSize))
                // The first page waits only a little for the second one.
                if (bytes > (item.kind === 'below' ? headSize : budget))
                    return false
                budget -= bytes
                return true
            })
            // Never a round trip for the second page alone.
            if (wanted.every(({ kind }) => kind === 'below')) return
            try {
                // eslint-disable-next-line no-await-in-loop -- One round of requests after the other.
                await this.#fetch(this.#missing(wanted, headSize), signal)
            } catch (error) {
                const needed = wanted.filter(({ kind }) => kind !== 'below')
                if (
                    error instanceof RentnerPdfError ||
                    signal?.aborted ||
                    needed.length === wanted.length
                )
                    throw error
                // The connection failed. The first page also shows without
                // the second one and without the view that the file asks for.
                wanted = needed
                // eslint-disable-next-line no-await-in-loop -- What has arrived is not requested again.
                await this.#fetch(this.#missing(wanted, headSize), signal)
            }
            pending = wanted
        }
    }

    /**
     * What is missing of the blocks of `size` bytes that hold `spans`. The
     * objects around one mostly belong to it, but nothing belongs to a stream.
     */
    #missing(spans: readonly Span[], size: number): Span[] {
        const blocks: Span[] = []
        for (const span of spans.toSorted((a, b) => a.start - b.start)) {
            const block = span.isStream ? streamBlockSize : size
            const start = Math.floor(span.start / block) * block
            const end = Math.min(
                Math.ceil(span.end / block) * block,
                this.#total,
            )
            const last = blocks.at(-1)
            if (last && start <= last.end + nearbyBytes)
                last.end = Math.max(last.end, end)
            else blocks.push({ start, end })
        }
        return blocks.flatMap(({ start, end }) => this.#gaps(start, end))
    }

    #gaps(start: number, end: number): Span[] {
        let cursor = start
        const gaps: Span[] = []
        for (const chunk of this.#chunks) {
            if (cursor >= end) break
            if (chunk.start > cursor)
                gaps.push({ start: cursor, end: Math.min(end, chunk.start) })
            cursor = Math.max(cursor, chunk.end)
        }
        if (cursor < end) gaps.push({ start: cursor, end })
        return gaps
    }

    // Receiving an unresolved object also fetches its neighboring objects.
    // Bound the number of round trips on fragmented or damaged documents.
    async load(id: number, signal: AbortSignal | undefined): Promise<Blob> {
        return (await this.#load(id, signal)).pdf
    }

    async #load(
        id: number,
        signal: AbortSignal | undefined,
    ): Promise<ViewerPdf> {
        // Two requests for the same bytes would overlap.
        if (this.#rest) await raceAbort(this.#rest, signal)
        const target = this.#index?.byId.get(id)
        const isPart =
            target &&
            this.#gaps(target.start, target.end).length > 0 &&
            this.#loads++ < 24
        await this.#fetch(
            isPart
                ? this.#missing([target], blockSize)
                : this.#gaps(0, this.#total),
            signal,
        )
        throwIfAborted(signal)
        return this.#file()
    }

    /** The file, or a smaller one with the objects that have arrived. */
    #file(): ViewerPdf {
        const [{ blob, bytes }] = this.#chunks as [Chunk]
        if (this.complete) return { pdf: blob, bytes }
        if (this.#index) return this.#snapshot(this.#index)
        throw new Error('Missing PDF range index')
    }

    async #fetch(
        gaps: readonly Span[],
        signal: AbortSignal | undefined,
    ): Promise<void> {
        for (let i = 0; i < gaps.length; i += 4) {
            // After a failure, the others still arrive: a new request for their
            // bytes would overlap.
            // eslint-disable-next-line no-await-in-loop -- Bounded batches of up to 4 concurrent ranges.
            const results = await Promise.allSettled(
                gaps
                    .slice(i, i + 4)
                    .map((gap) => this.#receive(gap.start, gap.end, signal)),
            )
            for (const result of results)
                if (result.status === 'rejected') throw result.reason
        }
    }

    async #receive(
        start: number,
        end: number,
        signal: AbortSignal | undefined,
    ) {
        const response = await fetch(this.#url, {
            signal,
            headers: { Range: `bytes=${start}-${end - 1}` },
        })
        const range = contentRange(response)
        if (
            range?.start !== start ||
            range.end !== end ||
            range.total !== this.#total ||
            version(response) !== this.#validator
        ) {
            void response.body?.cancel().catch(() => undefined)
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                'PDF changed or returned an inconsistent byte range',
            )
        }
        let seen = 0
        let parts: Bytes[]
        try {
            parts = await this.#read(response, signal, end - start, (e) => {
                const delta = e.loaded - seen
                if (delta > 0) {
                    seen = e.loaded
                    this.#inflight += delta
                    this.#report()
                }
            })
        } finally {
            this.#inflight -= seen
        }
        throwIfAborted(signal)
        this.#add(start, parts)
    }

    #add(start: number, received: Bytes[]): void {
        const chunks = this.#chunks
        const blob = new Blob(received)
        chunks.push({
            start,
            end: start + blob.size,
            parts: [blob],
            blob,
            bytes:
                this.#isOpening && blob.size <= lookAheadBytes
                    ? concatBytes(received)
                    : undefined,
        })
        chunks.sort((a, b) => a.start - b.start)
        for (let i = chunks.length - 1; i > 0; i--) {
            const left = chunks[i - 1]!
            const right = chunks[i]!
            if (left.end === right.start) {
                const parts = [...left.parts, ...right.parts]
                chunks.splice(i - 1, 2, {
                    start: left.start,
                    end: right.end,
                    parts,
                    blob: new Blob(parts),
                    bytes:
                        left.bytes && right.bytes
                            ? concatBytes([left.bytes, right.bytes])
                            : undefined,
                })
            }
        }
        this.#loaded += blob.size
        this.#report()
    }

    #snapshot({ entries, count, trailer }: Directory): ViewerPdf {
        const chunks = this.#chunks
        const header = entries[0]!.start
        const parts: (Blob | Bytes)[] = []
        function add({ blob, bytes, start }: Chunk, from: number, to: number) {
            parts.push(
                bytes
                    ? bytes.subarray(from - start, to - start)
                    : blob.slice(from - start, to - start),
            )
        }
        add(chunks[0]!, 0, header)
        let offset = header
        const rows = Array<string>(count).fill('0000000000 00000 f \n')
        rows[0] = '0000000000 65535 f \n'
        let ci = 0
        let run: Chunk | undefined
        let from = 0
        let to = 0
        function flush() {
            if (run) {
                add(run, from, to)
                run = undefined
            }
        }
        for (const { start, end, id, generation } of entries) {
            while (ci < chunks.length && chunks[ci]!.end <= start) ci++
            const chunk = chunks[ci]
            if (!chunk) break
            if (chunk.start > start || chunk.end < end) {
                flush()
                continue
            }
            if (run === chunk && to === start) to = end
            else {
                flush()
                run = chunk
                from = start
                to = end
            }
            rows[id] =
                String(offset).padStart(10, '0') + ' ' + generation + ' n \n'
            offset += end - start
        }
        flush()
        parts.push(
            utf8Encoder().encode(
                'xref\n0 ' +
                    count +
                    '\n' +
                    rows.join('') +
                    trailer +
                    'startxref\n' +
                    offset +
                    '\n%%EOF\n',
            ),
        )
        if (parts.some((part) => part instanceof Blob))
            return { pdf: new Blob(parts) }
        const bytes = concatBytes(parts as Bytes[])
        return { pdf: new Blob([bytes]), bytes }
    }
}
