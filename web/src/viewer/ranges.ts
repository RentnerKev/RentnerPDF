import { throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'

export const blockSize = 256 * 1024
interface Span {
    start: number
    end: number
}
interface Entry extends Span {
    id: number
    generation: string
}
interface Chunk extends Span {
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
    const tag = response.headers.get('etag')
    if (tag?.startsWith('"')) return tag
    const modified = response.headers.get('last-modified')
    if (modified && Number.isFinite(Date.parse(modified))) return modified
    return undefined
}

// A conservative fast path for a single classic xref table at the end of
// the file. The native reader still resolves all page trees and resources.
// Complex revisions, encryption and compressed tables use the original file.
async function directory(tail: Chunk) {
    const bytes = new Uint8Array(await tail.blob.arrayBuffer())
    const decode = new TextDecoder()
    const end = /startxref\s+(\d+)\s+%%EOF\s*$/.exec(
        decode.decode(bytes.subarray(-1024)),
    )
    if (!end) return
    const offset = Number(end[1])
    if (offset < tail.start || offset >= tail.end) return
    const table = decode.decode(bytes.subarray(offset - tail.start))
    const header = /^xref\s+0\s+(\d+)\s+/.exec(table)
    const count = Number(header?.[1])
    if (!header || count < 2 || count > 16384) return
    const row = /(\d{10}) (\d{5}) ([nf])\s+/y
    row.lastIndex = header[0].length
    const entries: Entry[] = []
    for (let id = 0; id < count; id++) {
        const match = row.exec(table)
        if (!match) return
        if (match[3] === 'f') continue
        const start = Number(match[1])
        if (!id || start < 8 || start >= offset) return
        entries.push({ start, end: offset, id, generation: match[2]! })
    }
    const trailer = table.slice(row.lastIndex)
    if (
        !/^trailer\s*<</.test(trailer) ||
        /\/Encrypt|\/Prev|\/XRefStm|#|[^\t\n\r -~]/.test(trailer)
    )
        return
    const root = /\/Root\s+(\d+)\s+\d+\s+R\b/.exec(trailer)
    entries.sort((a, b) => a.start - b.start)
    if (!root || !entries.length || entries[0]!.start > 1024) return
    for (let i = 1; i < entries.length; i++) {
        const current = entries[i]!
        const prior = entries[i - 1]!
        if (current.start === prior.start) return
        prior.end = current.start
    }
    return {
        entries,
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
) => Promise<Blob>
type Progress = (loaded: number, total: number) => void

// Retain only disjoint ranges of the original file. Each compact index is
// private to the renderer. Export always joins the original received bytes.
export class PdfRanges {
    readonly #chunks: Chunk[]
    #index?: Directory
    #requests = 0
    #loaded: number

    constructor(
        private readonly url: string,
        head: Blob,
        readonly total: number,
        private readonly validator: string,
        private readonly read: Download,
        private readonly progress: Progress,
    ) {
        this.#chunks = [{ start: 0, end: head.size, blob: head }]
        this.#loaded = head.size
        this.progress(head.size, total)
    }

    get complete(): boolean {
        return this.#loaded === this.total
    }

    async start(signal: AbortSignal | undefined): Promise<Blob> {
        if (this.total <= 2 * blockSize) return this.load(0, signal)
        await this.#receive(this.total - blockSize, this.total, signal)
        this.#index = await directory(this.#chunks.at(-1)!)
        throwIfAborted(signal)
        return this.load(this.#index?.root ?? 0, signal)
    }

    // Receiving an unresolved object also fetches its neighboring objects.
    // Bound the number of round trips on fragmented or damaged documents.
    async load(id: number, signal: AbortSignal | undefined): Promise<Blob> {
        const target = this.#index?.entries.find((entry) => entry.id === id)
        const all = !target || this.#requests >= 24
        const start = all ? 0 : Math.floor(target.start / blockSize) * blockSize
        const end = all
            ? this.total
            : Math.min(
                  Math.ceil(target.end / blockSize) * blockSize,
                  this.total,
              )
        let cursor = start
        const gaps: Span[] = []
        for (const chunk of this.#chunks) {
            if (cursor >= end) break
            if (chunk.start > cursor)
                gaps.push({ start: cursor, end: Math.min(end, chunk.start) })
            cursor = Math.max(cursor, chunk.end)
        }
        if (cursor < end) gaps.push({ start: cursor, end })
        for (const gap of gaps) {
            // oxlint-disable-next-line no-await-in-loop -- Keep progress ordered and avoid outstanding range requests on cancellation.
            await this.#receive(gap.start, gap.end, signal)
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
        const response = await fetch(this.url, {
            signal,
            headers: { Range: `bytes=${start}-${end - 1}` },
        })
        const range = contentRange(response)
        if (
            range?.start !== start ||
            range.end !== end ||
            range.total !== this.total ||
            version(response) !== this.validator
        ) {
            void response.body?.cancel().catch(() => undefined)
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                'PDF changed or returned an inconsistent byte range',
            )
        }
        const blob = await this.read(response, signal, end - start)
        throwIfAborted(signal)
        this.#chunks.push({ start, end, blob })
        this.#chunks.sort((a, b) => a.start - b.start)
        for (let i = this.#chunks.length - 1; i > 0; i--) {
            const left = this.#chunks[i - 1]!
            const right = this.#chunks[i]!
            if (left.end === right.start)
                this.#chunks.splice(i - 1, 2, {
                    start: left.start,
                    end: right.end,
                    blob: new Blob([left.blob, right.blob]),
                })
        }
        this.#loaded += blob.size
        this.progress(this.#loaded, this.total)
    }

    #snapshot({ entries, count, trailer }: Directory): Blob {
        const header = entries[0]!.start
        const parts: (Blob | string)[] = [
            this.#chunks[0]!.blob.slice(0, header),
        ]
        let offset = header
        const rows = Array<string>(count).fill('0000000000 00000 f \n')
        rows[0] = '0000000000 65535 f \n'
        for (const { start, end, id, generation } of entries) {
            const chunk = this.#chunks.find(
                (part) => part.start <= start && part.end >= end,
            )
            if (!chunk) continue
            parts.push(chunk.blob.slice(start - chunk.start, end - chunk.start))
            rows[id] =
                String(offset).padStart(10, '0') + ' ' + generation + ' n \n'
            offset += end - start
        }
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
