import { expect, test } from 'bun:test'
import { createEngine, document, page, text } from '@rentnerkev/pdf'
import { openPdf } from '@rentnerkev/pdf/viewer/core'
import { fixture } from '../fixtures.ts'

test('a document source brings its own fonts for the pages and the download', async () => {
    const openSans = fixture('fonts/OpenSans-Variable-Subset.ttf')
    const hebrew = fixture('fonts/NotoSansHebrew-Regular.ttf')
    const content = document({ lang: 'en' }, [
        page({}, [text('Title'), text({ lang: 'he' }, 'שלום')]),
    ])
    const fonts = [openSans, hebrew]
    const fontFallback = [
        { script: 'Hebr', language: 'he', families: ['Noto Sans Hebrew'] },
    ]
    const [own, standard] = await Promise.all([
        openPdf({
            document: content,
            fonts,
            defaultFont: false,
            fontFallback,
        }),
        openPdf({ document: content, fonts: [hebrew] }),
    ])
    const engine = await createEngine({
        fonts,
        defaultFont: false,
        fontFallback,
    })
    try {
        async function widthOf(pdf: typeof own) {
            return (await pdf.getPageContent(0)).text.find(
                (run) => run.text === 'Title',
            )!.width
        }
        expect(await widthOf(own)).not.toBeCloseTo(await widthOf(standard), 1)
        const file = await own.getPdfBlob()
        expect(Buffer.from(await file.arrayBuffer())).toEqual(
            Buffer.from(await engine.render(content)),
        )
    } finally {
        own.close()
        standard.close()
        await engine.close()
    }
})

test('a document source reports missing and broken fonts', async () => {
    const source = { document: document({}, [page({}, [text('Title')])]) }
    await expect(
        openPdf({ ...source, defaultFont: false }),
    ).rejects.toMatchObject({ code: 'FONT_NOT_FOUND' })
    await expect(
        openPdf({ ...source, fonts: [new Uint8Array(64)] }),
    ).rejects.toMatchObject({ code: 'UNSUPPORTED_FONT' })
})
