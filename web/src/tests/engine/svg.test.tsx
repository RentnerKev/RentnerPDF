import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import {
    createEngine,
    Document,
    document,
    Page,
    page,
    RentnerPdfError,
    Svg,
    svg,
    Text,
} from '../../index.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'

const chart = fixture('images/chart.svg')
const markup = new TextDecoder().decode(chart)

const nestedSvgDocument = (depth: number) =>
    document({}, [
        page({}, [
            svg({
                src: `<svg xmlns="http://www.w3.org/2000/svg">${'<g opacity=".95">'.repeat(depth)}<rect width="5" height="5"/>${'</g>'.repeat(depth)}</svg>`,
            }),
        ]),
    ])

const Child = (): string => 'label'

const lineOf = (marker: string): number =>
    readFileSync(import.meta.path, 'utf8')
        .split(/\r?\n/)
        .findIndex((line) => line.includes(marker)) + 1

describe('Svg', () => {
    test('renders markup and file bytes alike, through JSX and factories', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const fromJsx = await engine.render(
            <Document>
                <Page>
                    <Svg src={markup} alt="Revenue chart" className="w-64" />
                </Page>
            </Document>,
        )
        for (const src of [chart, chart.buffer as ArrayBuffer, markup]) {
            const pdf = engine.renderSync(
                document({}, [
                    page({}, [
                        svg({ src, alt: 'Revenue chart', className: 'w-64' }),
                    ]),
                ]),
            )
            expect(Buffer.compare(pdf, fromJsx)).toBe(0)
        }
        // Vectors, not a raster image; the label is real text.
        expect(pdfText(fromJsx)).not.toContain('/Subtype/Image')
        expect(pdfText(fromJsx)).toContain('/FontFile2')
    })

    test('native and WebAssembly render the same bytes', async () => {
        const doc = document({}, [page({}, [svg({ src: markup })])])
        const [native, wasm] = await Promise.all([
            createEngine({ fonts: [notoSans], backend: 'native' }),
            createEngine({ fonts: [notoSans], backend: 'wasm' }),
        ])
        const bytes = await Promise.all([native.render(doc), wasm.render(doc)])
        expect(Buffer.compare(bytes[0], bytes[1])).toBe(0)
    })

    test.each(['native', 'wasm'] as const)(
        '%s reports unsupported SVG features and rejects them in strict mode',
        async (backend) => {
            const src =
                '<svg xmlns="http://www.w3.org/2000/svg"><rect width="5" height="5" fill="url(https://example.com/paint) red"><animate attributeName="x"/></rect></svg>'
            const doc = document({}, [page({}, [svg({ src })])])
            const engine = await createEngine({ backend })
            const result = await engine.renderDetailed(doc)
            expect(result.warnings).toEqual([
                expect.objectContaining({
                    code: 'UNSUPPORTED_SVG_FEATURE',
                    message: expect.stringContaining('animation'),
                    path: 'pages[0].children[0]',
                }),
                expect.objectContaining({
                    code: 'UNSUPPORTED_SVG_FEATURE',
                    message: expect.stringContaining('external references'),
                    path: 'pages[0].children[0]',
                }),
            ])

            const strict = await createEngine({ backend, strict: true })
            await expect(strict.render(doc)).rejects.toMatchObject({
                code: 'UNSUPPORTED_IMAGE',
                path: 'pages[0].children[0]',
                warning: 'UNSUPPORTED_SVG_FEATURE',
            })
        },
    )

    test('WebAssembly enforces the depth limit before exhausting its stack', async () => {
        const engine = await createEngine({ backend: 'wasm' })
        expect(
            pdfText(await engine.render(nestedSvgDocument(254))),
        ).toStartWith('%PDF')
        await expect(
            engine.render(nestedSvgDocument(255)),
        ).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
            path: 'pages[0].children[0]',
        })
    })

    test('invalid markup fails with the code, path and JSX source', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const error = await engine
            .render(
                <Document>
                    <Page>
                        <Text>Chart</Text>
                        <Svg src="<svg" /> {/* marker: bad svg */}
                    </Page>
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'UNSUPPORTED_IMAGE',
            path: 'pages[0].children[1]',
        })
        expect(error).toHaveProperty(
            'source.lineNumber',
            lineOf('marker: bad svg'),
        )
    })

    test('takes no children', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const svgWithChildren = (
            // @ts-expect-error -- Svg declares no children.
            <Svg src={markup}>
                <Child />
            </Svg>
        )
        const error = await engine
            .render(
                <Document>
                    <Page>{svgWithChildren}</Page>
                </Document>,
            )
            .catch((caught: unknown) => caught)
        expect(error).toMatchObject({ code: 'INVALID_DOCUMENT' })
        expect(String(error)).toContain('<Svg> has no children')
    })
})
