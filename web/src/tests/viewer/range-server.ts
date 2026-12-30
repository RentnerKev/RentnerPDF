// PDFs of given objects, and a server that sends files in parts.
import { spyOn } from 'bun:test'

/** The size of the parts that the viewer requests. */
export const block = 64 * 1024
/** A comment of that many bytes. */
export function filler(bytes: number) {
    return `%${'x'.repeat(bytes)}\n`
}

/** A PDF of these objects in this order, by their numbers. */
export function pdfOf(
    objects: readonly (readonly [id: number, body: string])[],
    trailer = '',
): Uint8Array<ArrayBuffer> {
    let pdf = '%PDF-1.7\n'
    const rows = Array.from({ length: objects.length + 1 }, () => '')
    rows[0] = '0000000000 65535 f \n'
    for (const [id, body] of objects) {
        rows[id] = `${String(pdf.length).padStart(10, '0')} 00000 n \n`
        pdf += `${id} 0 obj\n${body}\nendobj\n`
    }
    const offset = pdf.length
    pdf += `xref\n0 ${rows.length}\n${rows.join('')}trailer\n<< /Size ${rows.length} /Root 1 0 R ${trailer}>>\nstartxref\n${offset}\n%%EOF\n`
    return new TextEncoder().encode(pdf)
}

/** Serves `file` in parts and lists them by round trip, in blocks. */
export function serve(
    file: Uint8Array<ArrayBuffer>,
    /** Whether the connection fails for the part that starts there. */
    refuse?: (start: number) => boolean,
) {
    const rounds: string[][] = []
    let round: string[] | undefined
    spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            async (_url: string | URL | Request, init?: RequestInit) => {
                const { Range } = (init?.headers ?? {}) as Record<
                    string,
                    string
                >
                const [, first, last] = /^bytes=(\d+)-(\d+)$/.exec(Range!)!
                const start = Number(first)
                const end = Math.min(Number(last) + 1, file.length)
                if (!round) rounds.push((round = []))
                round.push(`${start}-${end === file.length ? 'end' : end}`)
                // What is requested until then belongs to the same round.
                await Bun.sleep(5)
                round = undefined
                if (refuse?.(start)) throw new TypeError('Failed to fetch')
                return new Response(file.slice(start, end), {
                    status: 206,
                    headers: {
                        ETag: '"1"',
                        'Content-Range': `bytes ${start}-${end - 1}/${file.length}`,
                    },
                })
            },
            { preconnect: fetch.preconnect },
        ),
    )
    return rounds
}
