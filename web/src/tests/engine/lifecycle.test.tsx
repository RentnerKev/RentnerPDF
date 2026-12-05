// The engine lifecycle (Phase 7a) on both backends: fonts registered after
// creation reach later renders only, and close() refuses later calls with
// ENGINE_CLOSED, cancels renders in progress with ABORTED and releases
// the engine; `using` and `await using` close it.
import { describe, expect, test } from 'bun:test'
import { createElement, Suspense, use } from 'react'
import {
    createEngine,
    Document,
    type Engine,
    type EngineOptions,
    Page,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import {
    Document as ReactDocument,
    Page as ReactPage,
    renderToPdf,
    Text as ReactText,
} from '../../react.ts'
import { fixture, notoSans } from '../fixtures.ts'
import { eventually, labelDocument, longDocument } from './batch-documents.ts'

const settle = async (promise: Promise<unknown>): Promise<unknown> =>
    promise.then(
        () => undefined,
        (error: unknown) => error,
    )

const hebrew = fixture('fonts/NotoSansHebrew-Regular.ttf')

/** Latin and Hebrew text; the bundled Noto Sans lacks Hebrew. */
const mixed = (
    <Document>
        <Page>
            <Text>Rechnung</Text>
            <Text>שלום</Text>
        </Page>
    </Document>
)

const backends = ['native', 'wasm'] as const

const engineOn = (
    backend: (typeof backends)[number],
    options: EngineOptions = {},
): Promise<Engine> => createEngine({ ...options, backend })

const missingGlyphs = async (engine: Engine): Promise<number> =>
    (await engine.renderDetailed(mixed)).warnings.filter(
        (warning) => warning.code === 'MISSING_GLYPH',
    ).length

describe.each(backends)('registerFont on %s', (backend) => {
    test('reaches renders after the call, not the output of others', async () => {
        const engine = await engineOn(backend)
        const latin = await engine.render(labelDocument('Rechnung'))
        expect(await missingGlyphs(engine)).toBe(1)
        const registered = engine.registerFont(hebrew)
        // Registered before the call returns: a render called right after
        // already sees the font.
        const next = engine.renderDetailed(mixed)
        await registered
        expect(
            (await next).warnings.some((w) => w.code === 'MISSING_GLYPH'),
        ).toBe(false)
        expect(await missingGlyphs(engine)).toBe(0)
        // A document that does not use the font keeps its bytes.
        const again = await engine.render(labelDocument('Rechnung'))
        expect(Buffer.compare(again, latin)).toBe(0)
        await engine.close()
    })

    test('takes the bytes as Uint8Array or ArrayBuffer and checks them', async () => {
        const engine = await engineOn(backend, {
            fonts: [notoSans.slice().buffer],
            defaultFont: false,
        })
        await engine.registerFont(hebrew.slice().buffer)
        expect(await missingGlyphs(engine)).toBe(0)
        const invalid = await settle(
            engine.registerFont(new TextEncoder().encode('not a font')),
        )
        expect(invalid).toBeInstanceOf(RentnerPdfError)
        expect(invalid).toMatchObject({ code: 'UNSUPPORTED_FONT' })
        expect(await settle(engine.registerFont('font.ttf' as never))).toEqual(
            expect.any(TypeError),
        )
        await engine.close()
    })

    test('honours limits.maxFontBytes', async () => {
        const engine = await engineOn(backend, {
            limits: { maxFontBytes: 1000 },
            defaultFont: false,
        })
        expect(await settle(engine.registerFont(hebrew))).toMatchObject({
            code: 'LIMIT_EXCEEDED',
        })
        await engine.close()
    })
})

test('native and WebAssembly render a registered font to the same bytes', async () => {
    const [native, wasm] = await Promise.all(backends.map((b) => engineOn(b)))
    await Promise.all([
        native!.registerFont(hebrew),
        wasm!.registerFont(hebrew),
    ])
    const [a, b] = await Promise.all([
        native!.render(mixed),
        wasm!.render(mixed),
    ])
    expect(Buffer.compare(a, b)).toBe(0)
    await Promise.all([native!.close(), wasm!.close()])
})

describe.each(backends)('close on %s', (backend) => {
    test('later calls fail with ENGINE_CLOSED', async () => {
        const engine = await engineOn(backend)
        const closing = engine.close()
        expect(engine.close()).toBe(closing)
        await closing
        const closed = { code: 'ENGINE_CLOSED' }
        expect(await settle(engine.render(mixed))).toMatchObject(closed)
        expect(await settle(engine.renderDetailed(mixed))).toMatchObject(closed)
        expect(await settle(engine.registerFont(hebrew))).toMatchObject(closed)
        expect(() => engine.renderSync(mixed)).toThrow(RentnerPdfError)
        expect(() => engine.stats()).toThrow(/ENGINE_CLOSED|engine is closed/)
        const batch = engine.renderMany([mixed])[Symbol.asyncIterator]()
        expect(await settle(batch.next())).toMatchObject(closed)
        const stream = engine.renderToStream(mixed).getReader()
        expect(await settle(stream.read())).toMatchObject(closed)
        expect(
            await settle(
                renderToPdf(createElement(ReactDocument, null, null), {
                    engine,
                }),
            ),
        ).toMatchObject(closed)
        // The values read at creation stay.
        expect(engine.backend).toBe(backend)
    })

    test('a render still evaluating its components is aborted', async () => {
        const engine = await engineOn(backend)
        let resume: (() => void) | undefined
        const Slow = async () => {
            await new Promise<void>((resolve) => {
                resume = resolve
            })
            return <Text>late</Text>
        }
        const rendering = settle(
            engine.render(
                <Document>
                    <Page>
                        <Slow />
                    </Page>
                </Document>,
            ),
        )
        await engine.close()
        expect(resume).toBeDefined()
        resume?.()
        const error = await rendering
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect((error as Error).cause).toMatchObject({ code: 'ENGINE_CLOSED' })
    })

    test('a React render suspended without a caller signal is aborted', async () => {
        const engine = await engineOn(backend)
        const started = Promise.withResolvers<void>()
        const pending = new Promise<string>(() => undefined)
        const Slow = () => {
            started.resolve()
            return createElement(ReactText, null, use(pending))
        }
        const rendering = settle(
            renderToPdf(
                createElement(
                    ReactDocument,
                    null,
                    createElement(
                        ReactPage,
                        null,
                        createElement(
                            Suspense,
                            { fallback: null },
                            createElement(Slow),
                        ),
                    ),
                ),
                { engine },
            ),
        )
        await started.promise
        await engine.close()
        expect(await rendering).toMatchObject({
            code: 'ABORTED',
            cause: { code: 'ENGINE_CLOSED' },
        })
    })

    test('using and await using close the engine', async () => {
        let outer: Engine | undefined
        {
            await using engine = await engineOn(backend)
            outer = engine
            await engine.render(mixed)
        }
        expect(await settle(outer.render(mixed))).toMatchObject({
            code: 'ENGINE_CLOSED',
        })
        {
            using engine = await engineOn(backend)
            outer = engine
        }
        expect(() => outer.renderSync(mixed)).toThrow(RentnerPdfError)
    })
})

describe('close on native with renders in progress', () => {
    test('cancels them with ABORTED and resolves once they stopped', async () => {
        const engine = await engineOn('native', { threads: 1 })
        const document = longDocument(20_000)
        const running = settle(engine.render(document))
        const queued = settle(engine.renderDetailed(document))
        const withSignal = settle(
            engine.render(document, { signal: new AbortController().signal }),
        )
        expect(
            await eventually(() => {
                const { rendersActive, rendersQueued } = engine.stats()
                return rendersActive === 1 && rendersQueued === 2
            }, 5000),
        ).toBe(true)
        await engine.close()
        for (const error of await Promise.all([running, queued, withSignal])) {
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({
                code: 'ABORTED',
                cause: { code: 'ENGINE_CLOSED' },
            })
        }
    })

    test('ends a batch in progress', async () => {
        const engine = await engineOn('native', { threads: 1 })
        const documents = Array.from({ length: 50 }, () => longDocument(2_000))
        const results: unknown[] = []
        const batch = (async () => {
            for await (const result of engine.renderMany(documents)) {
                results.push(result)
                if (results.length === 1) void engine.close()
            }
        })()
        const error = await settle(batch)
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(results.length).toBeLessThan(documents.length)
    })
})
