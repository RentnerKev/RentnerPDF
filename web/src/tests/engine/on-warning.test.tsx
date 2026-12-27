// `onWarning` of the engine and of a render: every method passes on what
// `renderDetailed()` returns, and the PDFs stay the same.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    type EngineOptions,
    Page,
    type RenderOptions,
    type RenderWarning,
    Text,
    View,
} from '../../index.ts'
import * as React from '../../react.ts'
import { createWorkerEngine, serveRenderWorker } from '../../worker.ts'
import type { WorkerEngine } from '../../worker.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'

const unknown: object = { language: 'de' }
const input = (
    <Document>
        <Page>
            <View className="pading-4" {...unknown}>
                <Text className="font-[Missing]">Text</Text>
            </View>
        </Page>
    </Document>
)
const codes = ['UNKNOWN_PROPERTY', 'UNKNOWN_CLASS', 'UNREGISTERED_FONT']

type Options = Pick<EngineOptions, 'onWarning'>

async function openWorker(options: Options = {}): Promise<WorkerEngine> {
    const channel = new MessageChannel()
    serveRenderWorker(channel.port2)
    return createWorkerEngine({ worker: channel.port1, ...options })
}

const open: Record<
    string,
    (options?: Options) => Promise<Engine | WorkerEngine>
> = {
    native: (options) => createEngine({ backend: 'native', ...options }),
    wasm: (options) => createEngine({ backend: 'wasm', ...options }),
    worker: openWorker,
}

type Method = (
    engine: Engine | WorkerEngine,
    options: RenderOptions,
) => Promise<Uint8Array>

const methods: Record<string, Method> = {
    render: (engine, options) => engine.render(input, options),
    renderDetailed: async (engine, options) =>
        (await engine.renderDetailed(input, options)).pdf,
    renderPreview: (engine, options) => engine.renderPreview(input, options),
}

/** The methods that a worker engine does not have. */
const engineMethods: Record<
    string,
    (engine: Engine, options: RenderOptions) => Promise<Uint8Array>
> = {
    renderSync: async (engine, options) => engine.renderSync(input, options),
    renderToStream: (engine, options) =>
        new Response(engine.renderToStream(input, options)).bytes(),
    renderMany: async (engine, options) => {
        for await (const result of engine.renderMany([input], options)) {
            if (!result.ok) throw result.error
            return result.pdf
        }
        throw new Error('the batch has no result')
    },
    renderToPdf: (engine, options) =>
        React.renderToPdf(toReact(input), { engine, ...options }),
    renderToPdfDetailed: async (engine, options) =>
        (
            await React.renderToPdfDetailed(toReact(input), {
                engine,
                ...options,
            })
        ).pdf,
    renderToPreview: (engine, options) =>
        React.renderToPreview(toReact(input), { engine, ...options }),
}

/** All methods with the engines that have them. */
const cases = Object.keys(open).flatMap((name) => {
    const all: Record<string, unknown> =
        name === 'worker' ? methods : Object.assign({}, methods, engineMethods)
    return Object.entries(all).map(
        ([method, run]) => [name, method, run as Method] as const,
    )
})

describe('onWarning', () => {
    const quiet: Record<string, Engine | WorkerEngine> = {}
    const listening: Record<string, Engine | WorkerEngine> = {}
    let received: RenderWarning[] = []

    beforeAll(async () => {
        for (const [name, create] of Object.entries(open)) {
            // eslint-disable-next-line no-await-in-loop -- one engine after the other
            quiet[name] = await create()
            // eslint-disable-next-line no-await-in-loop -- one engine after the other
            listening[name] = await create({
                onWarning: (warning) => received.push(warning),
            })
        }
    })
    afterAll(async () => {
        await Promise.all(
            [...Object.values(quiet), ...Object.values(listening)].map(
                (engine) => engine.close(),
            ),
        )
    })

    test.each(cases)('%s engine: %s', async (name, method, run) => {
        const plain = quiet[name]!
        const { warnings } = await plain.renderDetailed(input)
        expect(warnings.map(({ code }) => code)).toEqual(codes as never)
        // React elements have no source.
        const expected =
            method.startsWith('renderTo') && method !== 'renderToStream'
                ? warnings.map(({ source: _, ...warning }) => warning)
                : warnings
        const pdf = await run(plain, {})

        const own: RenderWarning[] = []
        const withCallback = await run(plain, {
            onWarning: (warning) => own.push(warning),
        })
        expect(own).toMatchObject(expected)
        expect(own).toHaveLength(expected.length)
        expect(same(withCallback, pdf)).toBe(true)

        const engine = listening[name]!
        received = []
        expect(same(await run(engine, {}), pdf)).toBe(true)
        expect(received).toEqual(expected as RenderWarning[])

        // The callback of the render replaces that of the engine.
        received = []
        own.length = 0
        await run(engine, { onWarning: (warning) => own.push(warning) })
        expect(own).toHaveLength(expected.length)
        expect(received).toEqual([])
    })

    test.each(cases)(
        '%s engine: %s fails with what the callback throws',
        async (name, _, run) => {
            const error = new Error('no warnings, please')
            let calls = 0
            await expect(
                run(quiet[name]!, {
                    onWarning: () => {
                        calls += 1
                        throw error
                    },
                }),
            ).rejects.toBe(error)
            expect(calls).toBe(1)
        },
    )

    test('names the document of a batch', async () => {
        const engine = quiet['native'] as Engine
        const indices: number[] = []
        const batch = engine.renderMany([input, input], {
            onWarning: ({ code, index }) => {
                if (code === 'UNKNOWN_CLASS') indices.push(index)
            },
        })
        for await (const { ok } of batch) expect(ok).toBe(true)
        expect(indices.toSorted((a, b) => a - b)).toEqual([0, 1])
    })

    test('has to be a function', async () => {
        const wrong = { onWarning: 'console' } as unknown as Options
        const message = 'onWarning must be a function'
        await expect(createEngine(wrong)).rejects.toThrow(message)
        await expect(openWorker(wrong)).rejects.toThrow(message)
        await Promise.all(
            cases.map(([name, , run]) =>
                expect(
                    run(quiet[name]!, wrong as RenderOptions),
                ).rejects.toThrow(message),
            ),
        )
    })
})
