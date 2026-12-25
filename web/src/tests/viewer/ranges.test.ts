// Which parts of a PDF the viewer requests for the first page, and when.
import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import type { PdfRanges } from '../../viewer/ranges.ts'
import { snapshot } from '../../viewer/source.ts'

afterEach(() => mock.restore())

const block = 64 * 1024
function filler(bytes: number) {
    return `%${'x'.repeat(bytes)}\n`
}

/** A PDF of these objects in this order, by their numbers. */
function pdfOf(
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
function serve(file: Uint8Array<ArrayBuffer>, refuse?: () => boolean) {
    const rounds: string[][] = []
    let round: string[] | undefined
    spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            async (_url: string | URL | Request, init?: RequestInit) => {
                const { Range } = init?.headers as Record<string, string>
                const [, first, last] = /^bytes=(\d+)-(\d+)$/.exec(Range!)!
                const start = Number(first)
                const end = Math.min(Number(last) + 1, file.length)
                if (!round) rounds.push((round = []))
                round.push(`${start}-${end === file.length ? 'end' : end}`)
                // What is requested until then belongs to the same round.
                await Bun.sleep(5)
                round = undefined
                if (refuse?.()) throw new TypeError('Failed to fetch')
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

async function open(onProgress?: (loaded: number) => void) {
    let ranges: PdfRanges | undefined
    const input = await snapshot(
        'https://files.example.test/report.pdf',
        undefined,
        undefined,
        {
            onRanges: (value) => {
                ranges = value
            },
            onProgress: ({ loaded }) => onProgress?.(loaded),
        },
    )
    if (!('pdf' in input)) throw new Error('Expected a PDF')
    return { ranges, text: await input.pdf.text() }
}

const catalog = [1, '<< /Type /Catalog /Pages 2 0 R >>'] as const
const pages = [2, '<< /Type /Pages /Kids [3 0 R 4 0 R] >>'] as const

test('requests everything for the first page in one round trip', async () => {
    const file = pdfOf([
        catalog,
        [
            2,
            '<< /Type /Pages /Kids [3 0 R 4 0 R] /Resources << /Font << /F1 5 0 R >> >> >>',
        ],
        [3, '<< /Type /Page /Parent 2 0 R /Contents 7 0 R /Annots [6 0 R] >>'],
        [4, '<< /Type /Page /Parent 2 0 R /Contents 8 0 R >>'],
        [9, filler(5 * block)],
        [5, '<< /Type /Font /Subtype /Type0 >>'],
        [10, filler(3 * block)],
        [7, 'first page'],
        [11, filler(3 * block)],
        [6, 'comment'],
        [8, 'second page'],
        [12, filler(3 * block)],
    ])
    const rounds = serve(file)
    const { ranges, text } = await open()
    function at(needle: string) {
        return Math.floor(
            new TextDecoder().decode(file).indexOf(needle) / block,
        )
    }
    expect(rounds).toEqual([
        [`0-${block}`],
        [`${file.length - block}-end`],
        ['/Type /Font ', 'first page']
            .map(at)
            .map((n) => `${n * block}-${(n + 1) * block}`),
    ])
    expect(text).toContain('first page')
    expect(text).toContain('/Type0')
    // Comments and other pages wait for the engine.
    expect(text).not.toContain('comment')
    expect(text).not.toContain('second page')
    expect(ranges?.complete).toBe(false)
})

test('follows a font to its program, and leaves out what is too large', async () => {
    const file = pdfOf([
        catalog,
        pages,
        [
            3,
            '<< /Type /Page /Resources << /Font << /F1 5 0 R >> /XObject << /I 6 0 R >> >> >>',
        ],
        [4, '<< /Type /Page >>'],
        [5, '<< /Type /Font /FontDescriptor 7 0 R >>'],
        [8, filler(4 * block)],
        [7, '<< /FontFile2 9 0 R >>'],
        [10, filler(4 * block)],
        [9, '<< /Length 7 >>\nstream\nprogram\nendstream'],
        [6, `<< /Subtype /Image >>\nstream\n${filler(20 * block)}endstream`],
        [11, filler(4 * block)],
    ])
    const rounds = serve(file)
    const { text } = await open()
    expect(rounds).toHaveLength(4)
    expect(text).toContain('program')
    expect(text).not.toContain('/Image')
})

test('loads a file at once if its pages lie all over it', async () => {
    const file = pdfOf([
        catalog,
        [2, '<< /Type /Pages /Kids [3 0 R 4 0 R 5 0 R] >>'],
        [6, filler(1.5 * block)],
        [3, '<< /Type /Page >>'],
        [7, filler(1.5 * block)],
        [4, '<< /Type /Page >>'],
        [8, filler(1.5 * block)],
        [5, '<< /Type /Page >>'],
        [9, filler(1.5 * block)],
    ])
    const rounds = serve(file)
    const { ranges, text } = await open()
    expect(rounds).toHaveLength(3)
    expect(rounds[2]).toEqual([`${block}-${file.length - block}`])
    expect(ranges).toBeUndefined()
    expect(text).toBe(new TextDecoder().decode(file))
})

test('reads a cross-reference table that is longer than the last part', async () => {
    const file = pdfOf([
        catalog,
        [2, '<< /Type /Pages /Kids [3 0 R] >>'],
        [3, '<< /Type /Page /Contents 4 0 R >>'],
        [4, 'first page'],
        [5, filler(8 * block)],
        ...Array.from({ length: 5000 }, (_, i) => [i + 6, 'null'] as const),
    ])
    const rounds = serve(file)
    const { ranges, text } = await open()
    const table = new TextDecoder().decode(file).lastIndexOf('xref\n0 ')
    expect(rounds).toEqual([
        [`0-${block}`],
        [`${file.length - block}-end`],
        [`${table}-${file.length - block}`],
    ])
    expect(ranges?.complete).toBe(false)
    expect(text).toContain('first page')
})

test.each(['/Prev 5 ', '/Encrypt 5 0 R '])(
    'loads a file whose trailer has %s completely',
    async (entry) => {
        const file = pdfOf(
            [catalog, pages, [3, filler(4 * block)], [4, 'null'], [5, 'null']],
            entry,
        )
        const rounds = serve(file)
        const { ranges, text } = await open()
        expect(rounds).toHaveLength(3)
        expect(ranges).toBeUndefined()
        expect(text).toBe(new TextDecoder().decode(file))
    },
)

const small = pdfOf([
    catalog,
    [2, '<< /Type /Pages /Kids [3 0 R 4 0 R] >>'],
    [3, '<< /Type /Page >>'],
    [4, '<< /Type /Page /Contents 6 0 R >>'],
    [5, filler(4 * block)],
    [6, 'second page'],
    [7, filler(2 * block)],
])

test('loads the rest of a small file after the first page', async () => {
    const rounds = serve(small)
    const progress: number[] = []
    const { ranges } = await open((loaded) => progress.push(loaded))
    expect(rounds).toHaveLength(2)
    ranges!.finish()
    ranges!.finish()
    // The engine asks for the second page while the rest arrives.
    const file = await ranges!.load(4, undefined)
    expect(rounds).toHaveLength(3)
    expect(rounds[2]).toEqual([`${block}-${small.length - block}`])
    expect(await file.text()).toBe(new TextDecoder().decode(small))
    expect(progress.at(-1)).toBe(small.length)
    expect(progress).toEqual(progress.toSorted((a, b) => a - b))
})

test('asks again when the rest of a small file fails', async () => {
    let isOffline = false
    const rounds = serve(small, () => isOffline)
    const { ranges } = await open()
    isOffline = true
    ranges!.finish()
    await expect(ranges!.load(6, undefined)).rejects.toThrow('Failed to fetch')
    isOffline = false
    await ranges!.load(6, undefined)
    expect(rounds).toHaveLength(5)
})

test('does not load the rest of a large file or of a closed one', async () => {
    const large = pdfOf([
        catalog,
        [2, '<< /Type /Pages /Kids [3 0 R] >>'],
        [3, '<< /Type /Page >>'],
        [4, filler(12 * block)],
    ])
    const rounds = serve(large)
    const { ranges } = await open()
    ranges!.finish()
    expect(rounds).toHaveLength(2)
    ranges!.close()
    expect(ranges!.complete).toBe(false)
})
