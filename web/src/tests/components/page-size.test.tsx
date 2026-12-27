// Page sizes by name, in points and with units: the same with the own JSX
// runtime, the factories and React, on both engines.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    document,
    type Engine,
    Page,
    page,
    type PageSize,
    Text,
    text,
} from '../../index.ts'
import { renderToPdf } from '../../react.ts'
import { pdfText } from '../fixtures.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

function label(size: PageSize) {
    return (
        <Document>
            <Page size={size}>
                <Text>Label</Text>
            </Page>
        </Document>
    )
}

const millimeter = 72 / 25.4

describe.each(['native', 'wasm'] as const)('page sizes on %s', (backend) => {
    const engines: { engine?: Engine } = {}
    beforeAll(async () => {
        engines.engine = await createEngine({ backend })
    })
    afterAll(async () => {
        await engines.engine?.close()
    })

    test.each<[PageSize, number, number]>([
        [{ width: '100mm', height: '62mm' }, 100 * millimeter, 62 * millimeter],
        [{ width: '4in', height: 432 }, 288, 432],
        ['A6', 105 * millimeter, 148 * millimeter],
        ['B5', 176 * millimeter, 250 * millimeter],
        ['Tabloid', 792, 1224],
    ])('%j', async (size, width, height) => {
        const engine = engines.engine!
        const pdf = await engine.render(label(size))
        const box = /\/MediaBox\s*\[([^\]]+)\]/.exec(pdfText(pdf))?.[1]
        const [, , right, top] = (box ?? '').trim().split(/\s+/).map(Number)
        expect(right).toBeCloseTo(width, 1)
        expect(top).toBeCloseTo(height, 1)
        const others = await Promise.all([
            engine.render(document({}, [page({ size }, [text('Label')])])),
            renderToPdf(toReact(label(size)), { engine }),
        ])
        for (const other of others) expect(same(other, pdf)).toBe(true)
    })

    test('a length without an absolute unit names the page', async () => {
        const engine = engines.engine!
        const size = { width: '100%', height: '62mm' }
        const errors = await Promise.all([
            settle(engine.render(label(size))),
            settle(renderToPdf(toReact(label(size)), { engine })),
        ])
        for (const error of errors) {
            expect(error).toMatchObject({
                code: 'INVALID_DOCUMENT',
                message: expect.stringContaining(
                    'invalid value "100%", expected',
                ),
            })
        }
    })
})
