// Which parts of a PDF the viewer requests for the first page, and when.
import { afterEach, expect, mock, test } from 'bun:test'
import type { PdfRanges } from '../../viewer/ranges.ts'
import { snapshot } from '../../viewer/source.ts'
import { block, filler, pdfOf, serve } from './range-server.ts'

afterEach(() => mock.restore())

/** Where the last part of a large file starts: 1/32 of it, 16 to 64 KiB. */
function tailStart({ length }: Uint8Array): number {
    return (
        length -
        Math.min(Math.max(Math.ceil(length / 32), 16 * 1024), 64 * 1024)
    )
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
        [8, 'second page'],
        [12, filler(3 * block)],
        [6, 'comment'],
        [13, filler(3 * block)],
    ])
    const rounds = serve(file)
    const { ranges, text } = await open()
    // The content of a page comes alone, and other objects with those around.
    function part(needle: string, size: number) {
        const start =
            Math.floor(new TextDecoder().decode(file).indexOf(needle) / size) *
            size
        return `${start}-${start + size}`
    }
    expect(rounds).toEqual([
        [`0-${block}`],
        [`${tailStart(file)}-end`],
        [
            part('/Type /Font ', block),
            part('first page', 4096),
            part('second page', 4096),
        ],
    ])
    expect(text).toContain('first page')
    expect(text).toContain('/Type0')
    // The second page often shows below the first. Comments wait.
    expect(text).toContain('second page')
    expect(text).not.toContain('comment')
    expect(ranges?.complete).toBe(false)
})

test('requests the view that a document asks for with the first page', async () => {
    const file = pdfOf([
        [1, '<< /Type /Catalog /Pages 2 0 R /OpenAction 5 0 R >>'],
        pages,
        [3, '<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>'],
        [4, '<< /Type /Page /Parent 2 0 R >>'],
        [6, filler(5 * block)],
        [7, 'first page'],
        [8, filler(3 * block)],
        [5, '<< /S /GoTo /D [4 0 R /Fit] >>'],
        [9, filler(3 * block)],
    ])
    const rounds = serve(file)
    const { text } = await open()
    expect(rounds).toHaveLength(3)
    expect(text.includes('/GoTo')).toBe(true)
    expect(text.includes('first page')).toBe(true)
})

test('opens without the view or the second page if only they fail', async () => {
    const file = pdfOf([
        [1, '<< /Type /Catalog /Pages 2 0 R /OpenAction 5 0 R >>'],
        pages,
        [3, '<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>'],
        [4, '<< /Type /Page /Parent 2 0 R /Contents 10 0 R >>'],
        [6, filler(5 * block)],
        [7, 'first page'],
        [8, filler(3 * block)],
        [5, '<< /S /GoTo /D [4 0 R /Fit] >>'],
        [9, filler(3 * block)],
        [10, 'second page'],
        [11, filler(3 * block)],
    ])
    const content = new TextDecoder().decode(file)
    const failing = [content.indexOf('/GoTo'), content.indexOf('second page')]
    function isNear(start: number) {
        return failing.some((at) => start <= at && at < start + block)
    }
    const rounds = serve(file, isNear)
    const { ranges, text } = await open()
    // What has arrived is not requested again.
    expect(rounds.map((round) => round.length)).toEqual([1, 1, 3])
    expect(text.includes('first page')).toBe(true)
    expect(text.includes('/GoTo')).toBe(false)
    expect(ranges?.has(5)).toBe(true)

    // Without the first page, there is nothing to show.
    mock.restore()
    serve(file, (start) => start > block && start < tailStart(file))
    await expect(open()).rejects.toThrow('Could not download the PDF')
})

test('a page to open at does not hide what the first page needs', async () => {
    for (const destination of ['[3 0 R /Fit]', '[4 0 R /FitH null]']) {
        const file = pdfOf([
            [1, `<< /Type /Catalog /Pages 2 0 R /OpenAction ${destination} >>`],
            pages,
            [3, '<< /Type /Page /Parent 2 0 R /Contents 6 0 R >>'],
            [4, '<< /Type /Page /Parent 2 0 R /Contents 7 0 R >>'],
            [5, filler(5 * block)],
            [6, 'first page'],
            [7, 'second page'],
            [8, filler(3 * block)],
        ])
        mock.restore()
        const rounds = serve(file)
        // eslint-disable-next-line no-await-in-loop -- One server at a time.
        const { text } = await open()
        expect(rounds).toHaveLength(3)
        expect(text.includes('first page')).toBe(true)
        expect(text.includes('second page')).toBe(true)
    }
})

test('takes parts that are close to each other with one request', async () => {
    const file = pdfOf([
        catalog,
        [2, '<< /Type /Pages /Kids [3 0 R] >>'],
        [3, '<< /Type /Page /Contents [4 0 R 5 0 R 6 0 R] >>'],
        [7, filler(4 * block)],
        [4, 'first part'],
        [8, filler(8 * 1024)],
        [5, 'second part'],
        [9, filler(4 * block)],
        [6, 'third part'],
        [10, filler(4 * block)],
    ])
    const rounds = serve(file)
    const { text } = await open()
    expect(rounds).toHaveLength(3)
    expect(rounds[2]).toHaveLength(2)
    for (const name of ['first', 'second', 'third'])
        expect(text).toContain(`${name} part`)
})

test('never asks for the second page alone', async () => {
    const rounds = serve(small)
    const { text } = await open()
    expect(rounds).toHaveLength(2)
    expect(text).not.toContain('second page')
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
    expect(rounds[2]).toEqual([`${block}-${tailStart(file)}`])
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
        [`${tailStart(file)}-end`],
        [`${table}-${tailStart(file)}`],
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
    expect(rounds[2]).toEqual([`${block}-${tailStart(small)}`])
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
