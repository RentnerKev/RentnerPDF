// `debugLayout` of a render, of the engine and of the document: which one
// applies, in every method and in both JSX paths.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    createWorkerEngine,
    Document,
    type Engine,
    Page,
    type RenderOptions,
    renderToIrSync,
    serveRenderWorker,
    Text,
    View,
    type WorkerEngine,
} from '../../index.ts'
import * as React from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

type AnyEngine = Engine | WorkerEngine
type Choice = boolean | undefined

function letter(debugLayout?: Choice) {
    return (
        <Document {...(debugLayout === undefined ? {} : { debugLayout })}>
            <Page className="p-page">
                <View className="mb-4 border p-2">
                    <Text>Text</Text>
                </View>
            </Page>
        </Document>
    )
}

async function openWorker(debugLayout: Choice): Promise<WorkerEngine> {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    return createWorkerEngine({ worker: channel.port1, debugLayout })
}

const open: Record<string, (debugLayout: Choice) => Promise<AnyEngine>> = {
    native: (debugLayout) => createEngine({ backend: 'native', debugLayout }),
    wasm: (debugLayout) => createEngine({ backend: 'wasm', debugLayout }),
    worker: openWorker,
}

/** Whether a render shows the boxes, by its warning. */
async function shows(
    engine: AnyEngine,
    document: Choice,
    options?: RenderOptions,
): Promise<boolean> {
    const { warnings } = await engine.renderDetailed(letter(document), options)
    return warnings.some(({ code }) => code === 'DEBUG_LAYOUT')
}

describe.each(Object.keys(open))('debugLayout with the %s backend', (name) => {
    let plain: AnyEngine
    let on: AnyEngine
    let off: AnyEngine

    beforeAll(async () => {
        const start = open[name]!
        plain = await start(undefined)
        on = await start(true)
        off = await start(false)
    })
    afterAll(async () => {
        await Promise.all([plain.close(), on.close(), off.close()])
    })

    test('the render wins over the engine, and the engine over the document', async () => {
        const shown = await Promise.all([
            shows(plain, undefined),
            shows(plain, true),
            shows(on, undefined),
            shows(on, false),
            shows(off, true),
            shows(off, undefined, { debugLayout: true }),
            shows(on, true, { debugLayout: false }),
            shows(on, undefined, { debugLayout: undefined }),
        ])
        expect(shown).toEqual([
            false,
            true,
            true,
            true,
            false,
            true,
            false,
            true,
        ])
    })

    test('every method draws the boxes', async () => {
        const options = { debugLayout: true }
        const { pdf } = await plain.renderDetailed(letter(), options)
        const without = await plain.render(letter())
        expect(same(pdf, without)).toBe(false)
        expect(same(await plain.render(letter(), options), pdf)).toBe(true)
        expect(same(await on.render(letter()), pdf)).toBe(true)
        expect(same(await off.render(letter(true)), without)).toBe(true)
        const [preview, plainPreview] = await Promise.all([
            plain.renderPreview(letter(), options),
            plain.renderPreview(letter()),
        ])
        expect(preview.length).toBeGreaterThan(plainPreview.length)
        expect(same(await on.renderPreview(letter()), preview)).toBe(true)
    })
})

describe('debugLayout of an engine', () => {
    let engine: Engine
    let on: Engine

    beforeAll(async () => {
        engine = await createEngine()
        on = await createEngine({ debugLayout: true })
    })
    afterAll(async () => {
        await Promise.all([engine.close(), on.close()])
    })

    test('applies to synchronous renders, streams and batches', async () => {
        const options = { debugLayout: true }
        const pdf = await engine.render(letter(), options)
        expect(same(engine.renderSync(letter(), options), pdf)).toBe(true)
        expect(same(on.renderSync(letter()), pdf)).toBe(true)
        const stream = new Response(engine.renderToStream(letter(), options))
        expect(same(await stream.bytes(), pdf)).toBe(true)
        for await (const result of on.renderMany([letter()])) {
            expect(result.ok && same(result.pdf, pdf)).toBe(true)
        }
    })

    test('applies to React documents', async () => {
        const pdf = await engine.render(letter(), { debugLayout: true })
        const element = toReact(letter())
        const framed = toReact(letter(true))
        const [byRender, byEngine, byDocument, without] = await Promise.all([
            React.renderToPdf(element, { engine, debugLayout: true }),
            React.renderToPdf(element, { engine: on }),
            React.renderToPdf(framed, { engine }),
            React.renderToPdf(framed, { engine: on, debugLayout: false }),
        ])
        expect(same(byRender, pdf)).toBe(true)
        expect(same(byEngine, pdf)).toBe(true)
        expect(same(byDocument, pdf)).toBe(true)
        expect(same(without, await engine.render(letter()))).toBe(true)
        const { warnings } = await React.renderToPdfDetailed(framed, { engine })
        expect(warnings.map(({ code }) => code)).toEqual(['DEBUG_LAYOUT'])
    })

    test('a document with a standard fails', async () => {
        const archive = (
            <Document standard="pdf-a-3b" creationDate={new Date(0)}>
                <Page />
            </Document>
        )
        await engine.render(archive)
        await expect(
            engine.render(archive, { debugLayout: true }),
        ).rejects.toMatchObject({
            code: 'STANDARD_VIOLATION',
            path: 'debugLayout',
        })
    })

    test('the document keeps its own value', () => {
        expect(renderToIrSync(letter(true)).debugLayout).toBe(true)
        expect('debugLayout' in renderToIrSync(letter())).toBe(false)
    })
})
