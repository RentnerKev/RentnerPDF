// `QrCode` in both runtimes and as a node, read back from rendered pages of
// both engines. The encoder itself is tested in `qr/encode.test.ts`.
import { beforeAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    Document,
    document,
    type Engine,
    Page,
    page,
    QrCode,
    qrCode,
    type QrCodeProps,
    renderToIrSync,
    Svg,
} from '../../index.ts'
import type { SvgNodeInput } from '../../ir/Types/input.types.ts'
import * as React from '../../react.ts'
import { pagePixels, scanPage } from '../qr/scan.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

const value = 'https://example.com/orders/2026-0042?code=7f3a'
const engines: Partial<Record<'native' | 'wasm', Engine>> = {}

beforeAll(async () => {
    const [native, wasm] = await Promise.all([
        createEngine({ backend: 'native', strict: true }),
        createEngine({ backend: 'wasm', strict: true }),
    ])
    Object.assign(engines, { native, wasm })
})

function onPage(props: Partial<QrCodeProps> = {}) {
    return (
        <Document title="Order" lang="en">
            <Page size={{ width: 160, height: 160 }}>
                <QrCode value={value} alt="Order" {...props} />
            </Page>
        </Document>
    )
}

/** The markup and the flags of the node that a code becomes. */
function nodeOf(props: Partial<QrCodeProps> = {}): SvgNodeInput {
    const [node] = renderToIrSync(onPage(props)).pages[0]?.children ?? []
    if (node?.t !== 'svg') throw new Error('not a drawing')
    return node
}

async function message(props: unknown): Promise<string> {
    const error = await settle(
        Promise.resolve().then(() =>
            renderToIrSync(onPage(props as Partial<QrCodeProps>)),
        ),
    )
    return String(error)
}

describe('QrCode', () => {
    test.each(['native', 'wasm'] as const)(
        'is read back from a page of the %s engine at every size',
        async (backend) => {
            for (const className of [
                undefined,
                // 0.4 mm for each of the 41 modules.
                'w-[16.4mm]',
                'w-[50mm] text-blue-800',
            ]) {
                // eslint-disable-next-line no-await-in-loop -- One engine.
                const pdf = await engines[backend]!.render(
                    onPage({ className }),
                )
                // eslint-disable-next-line no-await-in-loop -- One viewer.
                expect(await scanPage(pdf)).toBe(value)
            }
        },
    )

    test('both engines, React and the node make the same bytes', async () => {
        const props = { value, alt: 'Order', className: 'text-red-700 w-40' }
        const size = { width: 160, height: 160 }
        const attributes = { title: 'Order', lang: 'en' }
        const expected = await engines.native!.render(onPage(props))
        const others = await Promise.all([
            engines.wasm!.render(onPage(props)),
            React.renderToPdf(
                react(
                    React.Document,
                    attributes,
                    react(React.Page, { size }, react(React.QrCode, props)),
                ),
                { engine: engines.native! },
            ),
            engines.native!.render(
                document(attributes, [page({ size }, [qrCode(props)])]),
            ),
        ])
        for (const pdf of others) expect(same(pdf, expected)).toBe(true)
    })

    test('has the text color of its class, and the page shows through', async () => {
        const pdf = await engines.native!.render(
            onPage({
                className: 'bg-[#ffff00] text-[#0000ff]',
                quietZone: false,
            }),
        )
        const { rgba, width } = await pagePixels(pdf, { scale: 2 })
        function pixel(x: number, y: number): number[] {
            const start = (y * 2 * width + x * 2) * 4
            return Array.from(rgba.subarray(start, start + 3))
        }
        // The dark ring of the finder and the light one inside.
        expect(pixel(1, 1)).toEqual([0, 0, 255])
        expect(pixel(2, 2)).toEqual([255, 255, 0])
    })

    test('takes the smallest code for the level and adds the quiet zone', () => {
        // 47 bytes: version 4 with 33 modules, or version 6 with 41.
        for (const [props, modules] of [
            [{}, 33 + 8],
            [{ errorCorrection: 'L' }, 29 + 8],
            [{ errorCorrection: 'H' }, 41 + 8],
            [{ quietZone: false }, 33],
        ] as const) {
            const side = modules * 2
            expect(nodeOf(props).src).toStartWith(
                `<svg xmlns="http://www.w3.org/2000/svg" width="${side}" height="${side}"><path d="M`,
            )
        }
    })

    test('keeps the attributes of an SVG and does not shrink', () => {
        const node = nodeOf({
            className: 'w-24',
            id: 'code',
            style: { marginTop: 4 },
        })
        expect(node).toMatchObject({
            alt: 'Order',
            className: 'shrink-0 w-24',
            id: 'code',
            style: { marginTop: 4 },
            tinted: true,
        })
        expect(node).not.toHaveProperty('value')
        const [plain] =
            renderToIrSync(
                <Document>
                    <Page>
                        <Svg src="<svg/>" />
                    </Page>
                </Document>,
            ).pages[0]?.children ?? []
        expect(plain).not.toHaveProperty('tinted')
    })

    test('is described by its value without an own text', async () => {
        const plain = { alt: undefined } as unknown as Partial<QrCodeProps>
        expect(nodeOf(plain).alt).toBe(value)
        expect(nodeOf({ ...plain, value: 'x'.repeat(200) }).alt).toHaveLength(
            200,
        )
        for (const unreadable of [
            'x'.repeat(201),
            'BCD\n002\n1\nSCT',
            'WIFI:T:WPA;S:Guests;P:example-password;;',
        ]) {
            expect(nodeOf({ ...plain, value: unreadable }).alt).toBe('QR code')
        }
        // A decoration has none.
        expect(nodeOf({ alt: '' }).alt).toBe('')
        expect(nodeOf({ ...plain, role: 'artifact' })).not.toHaveProperty('alt')

        // In strict mode, a tagged PDF fails without a description.
        function tagged(props: Partial<QrCodeProps>) {
            return (
                <Document title="Order" lang="en" tagged>
                    <Page>
                        <QrCode value={value} {...props} />
                    </Page>
                </Document>
            )
        }
        const engine = engines.native!
        const described = await engine.render(tagged({ alt: value }))
        expect(same(await engine.render(tagged({})), described)).toBe(true)
        await engine.render(tagged({ role: 'artifact' }))
        expect(
            same(
                await engine.render(onPage(plain)),
                await engine.render(onPage({ role: 'artifact', ...plain })),
            ),
        ).toBe(true)
    })

    test('explains a value that has no code', async () => {
        expect(await message({ value: '' })).toBe(
            'RentnerPdfError: <QrCode>: value must be a text, such as "https://example.com"; an empty code leads nowhere',
        )
        expect(await message({ value: 42 })).toContain('must be a text')
        expect(await message({ errorCorrection: 'high' })).toContain(
            'errorCorrection must be "L", "M", "Q" or "H"',
        )
        const text = await message({ value: `geheim ${'ä'.repeat(1500)}` })
        expect(text).toContain(
            'it has 3007 bytes, and errorCorrection="M" holds about 2331',
        )
        // It may be personal data, which has no place in a log.
        expect(text).not.toContain('geheim')
    })

    test('reports a property that it does not know in both runtimes', async () => {
        const unknown = { errorLevel: 'H' } as Partial<QrCodeProps>
        const engine = await createEngine({ backend: 'native' })
        const own = await engine.renderDetailed(onPage(unknown))
        const inReact = await React.renderToPdfDetailed(
            react(
                React.Document,
                null,
                react(
                    React.Page,
                    null,
                    react(React.QrCode, { value, alt: 'Order', ...unknown }),
                ),
            ),
            { engine },
        )
        for (const { warnings } of [own, inReact]) {
            expect(warnings).toHaveLength(1)
            expect(warnings[0]?.message).toContain('<QrCode>')
            expect(warnings[0]?.message).toContain('errorLevel')
        }
    })
})
