import { throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { blockSize } from './limits.ts'

const utf8Decoder = /* @__PURE__ */ new TextDecoder()

interface Span {
    start: number
    end: number
}
interface Entry extends Span {
    id: number
    generation: string
}
interface Chunk extends Span {
    parts: Blob[]
    blob: Blob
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

async function decodeBlob(blob: Blob): Promise<string> {
    return utf8Decoder.decode(await blob.arrayBuffer())
}

// A conservative fast path for a single classic xref table at the end of
// the file. The native reader still resolves all page trees and resources.
// Complex revisions, encryption and compressed tables use the original file.
async function directory(tail: Chunk) {
    const end = /startxref\s+(\d+)\s+%%EOF\s*$/.exec(
        await decodeBlob(tail.blob.slice(Math.max(0, tail.blob.size - 1024))),
    )
    if (!end) return
    const offset = Number(end[1])
    if (offset < tail.start || offset >= tail.end) return
    const table = await decodeBlob(tail.blob.slice(offset - tail.start))
    const header = /^xref\s+0\s+(\d+)\s+/.exec(table)
    const count = Number(header?.[1])
    if (!header || count < 2 || count > 16384) return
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

type Directory = NonNullable<Awaited<ReturnType<typeof directory>>>
type Download = (
    response: Response,
    signal: AbortSignal | undefined,
    expected: number,
    onProgress?: (event: { readonly loaded: number }) => void,
) => Promise<Blob>
type Progress = (loaded: number, total: number) => void

// Retain only disjoint ranges of the original file. Each compact index is
// private to the renderer. Export always joins the original received bytes.
export class PdfRanges {
    readonly #url: string
    readonly #total: number
    readonly #validator: string
    readonly #read: Download
    readonly #progress: Progress
    readonly #chunks: Chunk[]
    #index?: Directory
    #requests = 0
    #loaded: number
    #inflight = 0

    constructor(
        url: string,
        head: Blob,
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
        this.#chunks = [{ start: 0, end: head.size, parts: [head], blob: head }]
        this.#loaded = head.size
        this.#report()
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

    async start(signal: AbortSignal | undefined): Promise<Blob> {
        if (this.#total <= 2 * blockSize) return this.load(0, signal)
        await this.#receive(this.#total - blockSize, this.#total, signal)
        this.#index = await directory(this.#chunks.at(-1)!)
        throwIfAborted(signal)
        return this.#load(this.#index?.root ?? 0, signal, false)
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
    load(id: number, signal: AbortSignal | undefined): Promise<Blob> {
        return this.#load(id, signal, true)
    }

    async #load(
        id: number,
        signal: AbortSignal | undefined,
        escalate: boolean,
    ): Promise<Blob> {
        const target = this.#index?.byId.get(id)
        const all = !target || this.#requests >= 24
        const total = this.#total
        let gaps = this.#gaps(
            all ? 0 : Math.floor(target.start / blockSize) * blockSize,
            all
                ? total
                : Math.min(
                      Math.ceil(target.end / blockSize) * blockSize,
                      total,
                  ),
        )
        if (!all && escalate && !gaps.length) gaps = this.#gaps(0, total)
        for (let i = 0; i < gaps.length; i += 4) {
            // eslint-disable-next-line no-await-in-loop -- Bounded batches of up to 4 concurrent ranges.
            await Promise.all(
                gaps
                    .slice(i, i + 4)
                    .map((gap) => this.#receive(gap.start, gap.end, signal)),
            )
        }
        throwIfAborted(signal)
        if (this.complete) return this.#chunks[0]!.blob
        if (this.#index) return this.#snapshot(this.#index)
        throw new Error('Missing PDF range index')
    }

    async #receive(
        start: number,
        end: number,
        signal: AbortSignal | undefined,
    ) {
        this.#requests++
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
        let blob: Blob
        try {
            blob = await this.#read(response, signal, end - start, (e) => {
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
        const chunks = this.#chunks
        chunks.push({ start, end, parts: [blob], blob })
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
                })
            }
        }
        this.#loaded += blob.size
        this.#report()
    }

    #snapshot({ entries, count, trailer }: Directory): Blob {
        const chunks = this.#chunks
        const header = entries[0]!.start
        const parts: (Blob | string)[] = [chunks[0]!.blob.slice(0, header)]
        let offset = header
        const rows = Array<string>(count).fill('0000000000 00000 f \n')
        rows[0] = '0000000000 65535 f \n'
        let ci = 0
        let run: Chunk | undefined
        let from = 0
        let to = 0
        const flush = () => {
            if (run) {
                parts.push(run.blob.slice(from - run.start, to - run.start))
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
            'xref\n0 ' +
                count +
                '\n' +
                rows.join('') +
                trailer +
                'startxref\n' +
                offset +
                '\n%%EOF\n',
        )
        return new Blob(parts)
    }
}
