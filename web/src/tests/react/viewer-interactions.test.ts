import { expect, test } from 'bun:test'
import { createEngine } from '../../index.ts'
import { downloadName } from '../../react/viewer-files.ts'
import { safeViewerLink } from '../../react/viewer-links.ts'
import { findMatches, searchTerm } from '../../react/viewer-search.ts'
import { openPdf } from '../../viewer/core.ts'
import { corpusFonts } from '../corpus/theme.ts'

const run = (text: string, x = 0, y = 20) => ({
    text,
    x,
    y,
    width: 10 * text.length,
    height: 10,
})

test('finds literal text across font changes, line breaks and separately positioned words', () => {
    const runs = [
        run('In'),
        run('voice', 20),
        run('item', 80),
        run('42 (A+B)', 0, 34),
    ]
    expect(
        findMatches(runs, 2, searchTerm('INVOICE  ITEM\n42 (A+B)'), 30),
    ).toEqual([
        { page: 2, firstRun: 0, lastRun: 3, start: 0, end: 8, x: 0, y: 20 },
    ])
    expect(findMatches(runs, 2, searchTerm('item42'), 30)).toEqual([])
})

test('search preserves source offsets for ligatures, Unicode and repeated terms', () => {
    const runs = [run('Abc ﬃ  Straße STRASSE  🚲')]
    expect(findMatches(runs, 0, searchTerm('ffi'), 20)[0]).toMatchObject({
        start: 4,
        end: 5,
    })
    expect(
        findMatches(runs, 0, searchTerm('straße'), 20).map((hit) => [
            hit.start,
            hit.end,
        ]),
    ).toEqual([
        [7, 13],
        [14, 21],
    ])
    expect(findMatches(runs, 0, searchTerm('🚲'), 20)[0]).toMatchObject({
        start: 23,
        end: 25,
    })
    expect(findMatches(runs, 0, searchTerm('Straße'), 1)).toHaveLength(1)
    expect(findMatches(runs, 0, searchTerm('  '), 20)).toEqual([])
    expect(findMatches([{ ...run('AB'), angle: 90 }], 0, 'b', 10)[0]?.y).toBe(
        30,
    )
})

test('matches composed and decomposed accents while highlighting the original runs', () => {
    const runs = [run('Mu'), run('\u0308ller Müller', 20)]
    expect(findMatches(runs, 0, searchTerm('mü'), 10)).toMatchObject([
        { firstRun: 0, start: 0, lastRun: 1, end: 1 },
        { firstRun: 1, start: 6, lastRun: 1, end: 8 },
    ])
    expect(findMatches(runs, 0, searchTerm('MU\u0308LLER'), 10)).toHaveLength(2)
    expect(findMatches(runs, 0, searchTerm('Muller'), 10)).toHaveLength(0)
})

test('finds logical Arabic and Hebrew words across runs on the same line', () => {
    const arabic = [
        run('فات', 170),
        run('ور', 150),
        run('ة', 140),
        run('اليوم', 85),
    ]
    expect(
        findMatches(arabic, 0, searchTerm('فاتورة اليوم'), 10),
    ).toMatchObject([
        { firstRun: 0, start: 0, lastRun: 3, end: 5, x: 195, y: 20 },
    ])
    expect(findMatches(arabic, 0, searchTerm('فاتورةاليوم'), 10)).toEqual([])

    const hebrew = [
        { ...run('של', 20, 160), angle: 90 },
        { ...run('ום', 20, 140), angle: 90 },
        { ...run('עולם', 20, 95), angle: 90 },
    ]
    expect(findMatches(hebrew, 0, searchTerm('שלום עולם'), 10)).toMatchObject([
        { firstRun: 0, start: 0, lastRun: 2, end: 4, x: 20, y: 175 },
    ])
    expect(findMatches(hebrew, 0, searchTerm('שלוםעולם'), 10)).toEqual([])
})

test('finds complete RTL words after rendering and reopening a PDF with positioned marks', async () => {
    const texts = ['فاتورة', 'مرحبا بالعالم', 'שָׁלוֹם', 'שלום עולם']
    const engine = await createEngine({ fonts: corpusFonts })
    try {
        const bytes = await engine.render({
            pages: texts.map((text) => ({
                children: [
                    {
                        t: 'text',
                        text,
                        lang: text.startsWith('ש') ? 'he' : 'ar',
                    },
                ],
            })),
        })
        const pdf = await openPdf(bytes)
        try {
            const pages = await Promise.all(
                texts.map((_, index) => pdf.getPageContent(index)),
            )
            for (const [index, page] of pages.entries()) {
                const term = searchTerm(texts[index]!)
                expect(findMatches(page.text, index, term, 10)).toHaveLength(1)
            }
        } finally {
            pdf.close()
        }
    } finally {
        await engine.close()
    }
})

test('matches upper-case, standard, and final Greek sigma', () => {
    const runs = [run('ΟΣ ος οσ')]
    expect(findMatches(runs, 0, searchTerm('ος'), 10)).toMatchObject([
        { start: 0, end: 2 },
        { start: 3, end: 5 },
        { start: 6, end: 8 },
    ])
})

test('PDF links only navigate to safe external schemes', () => {
    for (const url of [
        'https://example.test/guide',
        'http://example.test/#item',
        'mailto:user@example.test',
        'tel:+4930123456',
    ])
        expect(safeViewerLink(url)).toBe(url)
    for (const url of [
        'javascript:alert(1)',
        'data:text/html,hi',
        'file:///c:/file',
        '//host',
        'https://one@two.test/',
        'http://',
        'https://test/\n',
        'https:\\example.test',
    ])
        expect(safeViewerLink(url)).toBeUndefined()
})

test('download uses a suggested name, a File name or a clean URL path with a PDF extension', () => {
    expect(downloadName('/docs/Invoice%201.PDF?token=abc#page=2')).toBe(
        'Invoice 1.PDF',
    )
    expect(downloadName(new URL('https://example.test/report?id=3'))).toBe(
        'document.pdf',
    )
    expect(downloadName(new Uint8Array([0]))).toBe('document.pdf')
    expect(downloadName(new File(['pdf'], 'sample.pdf'))).toBe('sample.pdf')
    expect(downloadName('invoice.pdf', 'another/name')).toBe('another_name.pdf')
})
