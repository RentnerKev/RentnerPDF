// `configurePdf()`: one setup for every render that gets no `engine`. The
// worker of the browser has its tests in worker/shared-engine.test.ts, and
// Cloudflare Workers in workerd.test.ts.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import {
    configurePdf,
    createEngine,
    Document,
    exportPages,
    getInvoiceFile,
    mergePdfs,
    Page,
    pdfResponse,
    previewResponse,
    render,
    renderDetailed,
    renderPreview,
    renderToStream,
    renderXmlInvoice,
    Text,
    type Engine,
    type EngineOptions,
    type PdfConfig,
} from '../../index.ts'
import * as react from '../../react.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'

const brand = { theme: { '--color-brand': '#0f766e' } } satisfies EngineOptions
const letter = (
    <Document>
        <Page>
            <Text className="text-brand">Total</Text>
        </Page>
    </Document>
)
const reactLetter = createElement(
    react.Document,
    null,
    createElement(
        react.Page,
        null,
        createElement(react.Text, { className: 'text-brand' }, 'Total'),
    ),
)
const request = new Request('http://localhost/letter.pdf')

let plain: Engine
let branded: Engine
/** The letter with the options of `brand`. */
let brandedLetter: Buffer
beforeAll(async () => {
    ;[plain, branded] = await Promise.all([createEngine(), createEngine(brand)])
    brandedLetter = Buffer.from(await branded.render(letter))
    expect(isBrand(await plain.render(letter))).toBe(false)
})

function isBrand(pdf: Uint8Array): boolean {
    return brandedLetter.equals(pdf)
}

// Without options, the shared engine is as before for the other tests.
afterAll(async () => {
    configurePdf({})
    await Promise.all([plain.close(), branded.close()])
})

describe('configurePdf()', () => {
    test('sets up every function that renders without an engine', async () => {
        configurePdf(brand)
        const pdfs = await Promise.all([
            render(letter),
            renderDetailed(letter).then(({ pdf }) => pdf),
            new Response(renderToStream(letter)).bytes(),
            pdfResponse(request, letter).then((response) => response.bytes()),
            react.renderToPdf(reactLetter),
            react.renderToPdfDetailed(reactLetter).then(({ pdf }) => pdf),
            react
                .pdfResponse(request, reactLetter)
                .then((response) => response.bytes()),
        ])
        for (const pdf of pdfs) expect(isBrand(pdf)).toBe(true)
    })

    test('sets up the live preview', async () => {
        const body = JSON.stringify({ input: {}, request: '' })
        function post() {
            return new Request('http://localhost/preview', {
                method: 'POST',
                body,
            })
        }
        const expected = Buffer.from(await branded.renderPreview(letter))
        expect(expected.equals(await plain.renderPreview(letter))).toBe(false)

        configurePdf(brand)
        const previews = await Promise.all([
            renderPreview(letter),
            previewResponse(post(), () => letter).then((response) =>
                response.bytes(),
            ),
            react.renderToPreview(reactLetter),
            react
                .previewResponse(post(), () => reactLetter)
                .then((response) => response.bytes()),
        ])
        for (const preview of previews)
            expect(expected.equals(preview)).toBe(true)
    })

    test('sets up the functions that read PDFs and invoices', async () => {
        const two = await plain.render(
            <Document>
                <Page />
                <Page />
            </Document>,
        )
        const xml = fixture('zugferd/factur-x.xml')
        configurePdf({ limits: { maxPages: 1, maxAssetBytes: 100 } })
        const errors = await Promise.all(
            [
                exportPages(two, { pages: [0, 1] }),
                mergePdfs([two, two]),
                getInvoiceFile(two),
            ].map(settle),
        )
        for (const error of errors)
            expect(error).toMatchObject({ code: 'LIMIT_EXCEEDED' })
        configurePdf({ fonts: [notoSans], defaultFont: false })
        const view = await renderXmlInvoice(xml, { fileName: 'factur-x.xml' })
        expect(pdfText(view).includes('NotoSans-Bold')).toBe(false)
    })

    test('an own engine still wins', async () => {
        configurePdf(brand)
        const pdfs = await Promise.all([
            pdfResponse(request, letter, { engine: plain }).then((response) =>
                response.bytes(),
            ),
            react.renderToPdf(reactLetter, { engine: plain }),
            createEngine().then((engine) => engine.render(letter)),
        ])
        expect(pdfs.map(isBrand)).toEqual([false, false, false])
    })

    test('a function runs once, with the first render', async () => {
        let calls = 0
        configurePdf(async () => {
            calls += 1
            await Promise.resolve()
            return brand
        })
        expect(calls).toBe(0)
        const pdfs = await Promise.all([render(letter), render(letter)])
        expect(pdfs.map(isBrand)).toEqual([true, true])
        await react.renderToPdf(reactLetter)
        expect(calls).toBe(1)
    })

    test.each<[string, () => PdfConfig]>([
        [
            'a function that throws',
            () => {
                let calls = 0
                return () => {
                    calls += 1
                    if (calls === 1) throw new Error('no such font file')
                    return brand
                }
            },
        ],
        [
            'a function that rejects',
            () => {
                let calls = 0
                return async () => {
                    calls += 1
                    if (calls === 1) throw new Error('no such font file')
                    return brand
                }
            },
        ],
    ])('%s is tried again by the next render', async (_name, create) => {
        configurePdf(create())
        const failed = await Promise.all([
            settle(render(letter)),
            settle(render(letter)),
        ])
        expect(failed.map(String)).toEqual([
            'Error: no such font file',
            'Error: no such font file',
        ])
        expect(isBrand(await render(letter))).toBe(true)
    })

    test('wrong options fail with the render, like those of createEngine()', async () => {
        configurePdf({ threads: 0 })
        const [failed, expected] = await Promise.all([
            settle(render(letter)),
            settle(createEngine({ threads: 0 })),
        ])
        expect(String(failed)).toBe(String(expected))
    })

    test('mistakes in the theme are warnings, once', async () => {
        const warnings: string[] = []
        configurePdf({
            theme: { '--color-brand': 'not a color' },
            onWarning: ({ code }) => warnings.push(code),
        })
        await render(<Document />)
        await render(<Document />)
        expect(warnings).toEqual(['INVALID_THEME'])
    })

    test('a render that is stopped does not wait for the function', async () => {
        configurePdf(() => new Promise<EngineOptions>(() => undefined))
        const controller = new AbortController()
        const { signal } = controller
        const timeoutMs = 5
        const stopped = [
            render(letter, { signal }),
            renderDetailed(letter, { signal }),
            new Response(renderToStream(letter, { signal })).bytes(),
            exportPages(new Uint8Array(), { pages: [0], signal }),
            pdfResponse(request, letter, { timeoutMs }),
            react.renderToPdf(reactLetter, { signal }),
            react.renderToPdf(reactLetter, { timeoutMs }),
        ].map(settle)
        controller.abort()
        for (const error of await Promise.all(stopped))
            expect(error).toMatchObject({ code: 'ABORTED' })
    })

    test('the options of the browser change nothing here', async () => {
        const browser = { theme: {}, fonts: ['/fonts/Missing.ttf'] }
        configurePdf({ ...brand, browser })
        expect(isBrand(await render(letter))).toBe(true)
        configurePdf(() => ({ ...brand, browser }))
        expect(isBrand(await render(letter))).toBe(true)
    })

    test('the same options, changed and set again, apply', async () => {
        const options: { theme?: EngineOptions['theme'] } = {}
        configurePdf(options)
        expect(isBrand(await render(letter))).toBe(false)
        options.theme = brand.theme
        configurePdf(options)
        expect(isBrand(await render(letter))).toBe(true)
    })

    test('another call replaces all options for the next renders', async () => {
        configurePdf(brand)
        const running = render(letter)
        configurePdf({ rootFontSize: 20 })
        const next = render(letter)
        const [first, second] = await Promise.all([running, next])
        expect([first, second].map(isBrand)).toEqual([true, false])
        const withoutOptions = Buffer.from(await plain.render(letter))
        expect(withoutOptions.equals(second)).toBe(false)
    })

    test('a late failure of older options changes nothing', async () => {
        const opening = Promise.withResolvers<EngineOptions>()
        configurePdf(() => opening.promise)
        const failing = settle(render(letter))
        let calls = 0
        configurePdf(() => {
            calls += 1
            return brand
        })
        await render(letter)
        opening.reject(new Error('too late'))
        expect(String(await failing)).toBe('Error: too late')
        expect(isBrand(await render(letter))).toBe(true)
        expect(calls).toBe(1)
    })

    test.each([
        ['nothing', undefined],
        ['null', null],
        ['a path', 'pdf.config.ts'],
        ['a promise', Promise.resolve(brand)],
        ['a list', [notoSans]],
    ])('explains %s as an argument', (_name, config) => {
        expect(() => configurePdf(config as PdfConfig)).toThrow(
            "configurePdf() takes an object with options, such as { fonts: ['fonts/Brand.ttf'] }, or a function that returns one",
        )
    })
})
