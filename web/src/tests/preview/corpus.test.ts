// Every page of the corpus in the live preview against the exported PDF: the
// same pages, sizes, characters, text areas and links. The browser checks in
// tests/e2e/fixtures/vite-preview compare the pixels.
import { afterAll, beforeAll, expect, test } from 'bun:test'
import { createEngine, type Engine } from '../../index.ts'
import type { PdfElement } from '../../jsx/Types/element.types.ts'
import { PreviewSession } from '../../preview/session.ts'
import type { LiveDocument } from '../../preview/document.ts'
import { openPdf, type PdfPageContent } from '../../viewer/core.ts'
import { corpusDocuments } from '../corpus/documents.tsx'
import { corpusFonts, corpusTheme } from '../corpus/theme.ts'
import { fixture } from '../fixtures.ts'
import { installFakeCanvas } from './fake-canvas.ts'

let engine: Engine
/** The documents with a letterhead, and the lines in it with their places. */
const withLetterhead = new Set([
    'graphics',
    'invoice-document',
    'page-templates',
])
let stationery: ReadonlySet<string>
let removeFakeCanvas: () => void

/** A line and its place, as documents can repeat the text of a letterhead. */
function placed({ text, x, y }: PdfPageContent['text'][number]): string {
    return `${text} at ${Math.round(x)}, ${Math.round(y)}`
}

beforeAll(async () => {
    removeFakeCanvas = installFakeCanvas()
    engine = await createEngine({ fonts: corpusFonts, theme: corpusTheme })
    const letterhead = await openPdf(fixture('pdf/letterhead.pdf'))
    const { text } = await letterhead.getPageContent(0)
    letterhead.close()
    stationery = new Set(text.map(placed))
})
afterAll(() => {
    removeFakeCanvas()
    return engine.close()
})

/** Longer documents repeat their pages. */
const MAX_PAGES = 12

function preview(element: PdfElement) {
    const shown = Promise.withResolvers<LiveDocument>()
    const session = new PreviewSession<PdfElement>({
        render: (input, { request }) =>
            engine.renderPreview(input, { request }),
        onChange: (snapshot) => {
            if (snapshot.kind === 'pages') shown.resolve(snapshot.document)
            else shown.reject(new Error('expected pages'))
        },
        onError: shown.reject,
    })
    session.connect()
    session.update(element)
    return { document: shown.promise, session }
}

/** The characters without spaces, in an order both sides share. */
function characters(text: PdfPageContent['text']): string {
    return (
        text
            .map((run) => run.text)
            .join('')
            .match(/\S/gu) ?? []
    )
        .toSorted()
        .join('')
}

/** The sides of the text; the height of a run is the font's in one of them. */
function sides(text: PdfPageContent['text']) {
    return [
        [Math.min(...text.map((run) => run.x)), 1],
        [Math.max(...text.map((run) => run.x + run.width)), 1],
        [Math.min(...text.map((run) => run.y)), 8],
        [Math.max(...text.map((run) => run.y + run.height)), 8],
    ] as const
}

for (const { name, element } of corpusDocuments)
    test(`${name} has the content of its PDF`, async () => {
        const { document, session } = preview(element)
        const live = await document
        const pdf = await openPdf(await engine.render(element))
        try {
            expect(live.pageCount).toBe(pdf.pageCount)
            const count = Math.min(pdf.pageCount, MAX_PAGES)
            for (let index = 0; index < count; index++) {
                const size = pdf.getPageSize(index)
                expect(live.getPageSize(index).width).toBeCloseTo(size.width, 1)
                expect(live.getPageSize(index).height).toBeCloseTo(
                    size.height,
                    1,
                )
                // eslint-disable-next-line no-await-in-loop -- one page after another
                const [actual, expected] = await Promise.all([
                    live.getPageContent(index),
                    pdf.getPageContent(index),
                ])
                // The preview shows a letterhead as a picture.
                const text = expected.text.filter(
                    (run) =>
                        !withLetterhead.has(name) ||
                        !stationery.has(placed(run)),
                )
                expect(characters(actual.text)).toBe(characters(text))
                expect(actual.links).toHaveLength(expected.links.length)
                if (text.length === 0) continue
                const shown = sides(actual.text)
                for (const [side, [value, tolerance]] of sides(text).entries())
                    expect(Math.abs(shown[side]![0] - value)).toBeLessThan(
                        tolerance,
                    )
            }
        } finally {
            pdf.close()
            session.disconnect()
        }
    })
