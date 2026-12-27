// `Engine.renderMany`: input order, bounded admission (backpressure),
// per-document errors, `stopOnError`, cancellation and both backends.
import { describe, expect, test } from 'bun:test'
import { getEventListeners } from 'node:events'
import { EngineLifecycle } from '../../engine/lifecycle.ts'
import { internalsOf } from '../../engine/markup.ts'
import { renderBatch } from '../../engine/render-many.ts'
import { warningReporter } from '../../engine/warning-reporter.ts'
import {
    type BatchResult,
    createEngine,
    Document,
    type DocumentInput,
    Page,
    type RenderInput,
    type RenderResult,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import {
    brokenDocument,
    eventually,
    labelDocument,
    longDocument,
} from './batch-documents.ts'

async function collect(
    batch: AsyncIterable<BatchResult>,
): Promise<BatchResult[]> {
    const items: BatchResult[] = []
    for await (const item of batch) items.push(item)
    return items
}

/** A generator that counts how many documents were read from it. */
function counted(documents: readonly RenderInput[]) {
    const state = { pulled: 0, closed: false }
    function* generate(): Generator<RenderInput> {
        try {
            for (const document of documents) {
                state.pulled += 1
                yield document
            }
        } finally {
            state.closed = true
        }
    }
    return { state, documents: generate() }
}

/** An async input that yields a document every few milliseconds. */
async function* slowDocuments(count: number): AsyncGenerator<DocumentInput> {
    for (let index = 0; index < count; index += 1) {
        // eslint-disable-next-line no-await-in-loop -- a slow source, like a database cursor
        await new Promise((resolve) => setTimeout(resolve, 2))
        yield labelDocument(`async ${index}`)
    }
}

function pdfOf(item: BatchResult | undefined): Uint8Array {
    // eslint-disable-next-line @typescript-eslint/no-base-to-string -- any value describes the failure
    if (item?.ok !== true) throw new Error(`not rendered: ${String(item)}`)
    return item.pdf
}

describe('renderMany', () => {
    test('counts completed documents waiting to be read toward concurrency', async () => {
        const { state, documents } = counted(
            Array.from({ length: 10 }, (_, index) =>
                labelDocument(String(index)),
            ),
        )
        const result: RenderResult = {
            pdf: new Uint8Array(),
            pageCount: 1,
            warnings: [],
            diagnostics: [],
            imageDiagnostics: [],
        }
        const blocked = Promise.withResolvers<RenderResult>()
        let started = 0
        let running = 0
        let peak = 0
        const batch = renderBatch(
            documents,
            { concurrency: 2 },
            4,
            async () => {
                started += 1
                running += 1
                peak = Math.max(peak, running)
                try {
                    return started === 1 ? await blocked.promise : result
                } finally {
                    running -= 1
                }
            },
            new EngineLifecycle(),
            warningReporter(undefined),
        )
        expect(state.pulled).toBe(0)
        const first = batch.next()
        expect(state.pulled).toBe(2)
        try {
            // Give the pump a turn to exceed the limit if the bound is broken.
            await Bun.sleep(0)
            expect(started).toBe(2)
            expect(state.pulled).toBe(2)
        } finally {
            blocked.resolve(result)
        }
        expect((await first).value).toMatchObject({ index: 0 })
        const rest = await collect(batch)
        expect(rest.map(({ index }) => index)).toEqual([
            1, 2, 3, 4, 5, 6, 7, 8, 9,
        ])
        expect(peak).toBe(2)
        expect(state.closed).toBe(true)
    })

    test('reports an async source error after its admitted documents', async () => {
        const error = new Error('the document source failed')
        async function* source(): AsyncGenerator<RenderInput> {
            await Promise.resolve()
            yield labelDocument('first')
            yield labelDocument('second')
            throw error
        }
        const batch = renderBatch(
            source(),
            {},
            4,
            () =>
                Promise.resolve({
                    pdf: new Uint8Array(),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                    imageDiagnostics: [],
                }),
            new EngineLifecycle(),
            warningReporter(undefined),
        )
        expect((await batch.next()).value).toMatchObject({ index: 0, ok: true })
        expect((await batch.next()).value).toMatchObject({ index: 1, ok: true })
        await expect(batch.next()).rejects.toBe(error)
    })

    test('aborts while waiting for an async source and discards its pending input', async () => {
        const input = Promise.withResolvers<IteratorResult<RenderInput>>()
        const closed = Promise.withResolvers<IteratorResult<RenderInput>>()
        let returned = 0
        const source: AsyncIterable<RenderInput> = {
            [Symbol.asyncIterator]() {
                return {
                    next: () => input.promise,
                    return: () => {
                        returned += 1
                        return closed.promise
                    },
                }
            },
        }
        const controller = new AbortController()
        let rendered = 0
        const batch = renderBatch(
            source,
            { signal: controller.signal },
            4,
            () => {
                rendered += 1
                throw new Error(
                    'an input read before abort must not be rendered after abort',
                )
            },
            new EngineLifecycle(),
            warningReporter(undefined),
        )
        const first = batch.next()
        const cause = new Error('cancelled')
        controller.abort(cause)
        await expect(first).rejects.toMatchObject({ code: 'ABORTED', cause })
        expect(returned).toBe(1)
        input.resolve({ done: false, value: labelDocument('too late') })
        closed.resolve({ done: true, value: undefined })
        await Bun.sleep(0)
        expect(rendered).toBe(0)
        expect(await batch.next()).toMatchObject({ done: true })
    })

    test('accepts safe integer limits without allocating the whole reorder window', async () => {
        const batch = renderBatch(
            [labelDocument('one')],
            { concurrency: Number.MAX_SAFE_INTEGER },
            4,
            () =>
                Promise.resolve({
                    pdf: new Uint8Array(),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                    imageDiagnostics: [],
                }),
            new EngineLifecycle(),
            warningReporter(undefined),
        )
        expect(await collect(batch)).toMatchObject([{ index: 0, ok: true }])
    })

    test('a large concurrency limit still lets the consumer stop a synchronous source early', async () => {
        const document = labelDocument('one')
        const { state, documents } = counted(
            Array<RenderInput>(512).fill(document),
        )
        const batch = renderBatch(
            documents,
            { concurrency: Number.MAX_SAFE_INTEGER },
            4,
            () =>
                Promise.resolve({
                    pdf: new Uint8Array(),
                    pageCount: 1,
                    warnings: [],
                    diagnostics: [],
                    imageDiagnostics: [],
                }),
            new EngineLifecycle(),
            warningReporter(undefined),
        )
        expect((await batch.next()).value).toMatchObject({ index: 0, ok: true })
        await batch.return()
        expect(state.pulled).toBeLessThan(512)
        expect(state.closed).toBe(true)
    })

    test('a failed iterator does not retain a listener on the engine', async () => {
        await using engine = await createEngine()
        const signal = internalsOf(engine).lifecycle.closeSignal
        const listeners = getEventListeners(signal, 'abort').length
        const error = new Error('the document source is closed')
        const documents: Iterable<RenderInput> = {
            [Symbol.iterator]() {
                throw error
            },
        }

        await expect(collect(engine.renderMany(documents))).rejects.toBe(error)
        expect(getEventListeners(signal, 'abort')).toHaveLength(listeners)
    })

    test('yields every document in input order with its index', async () => {
        const engine = await createEngine({ threads: 4 })
        // Long and short documents mixed: later ones finish first.
        const documents: DocumentInput[] = [
            longDocument(900),
            labelDocument('one'),
            longDocument(300),
            labelDocument('three'),
            labelDocument('four'),
            longDocument(600),
        ]
        const items = await collect(engine.renderMany(documents))
        expect(items.map((item) => item.index)).toEqual([0, 1, 2, 3, 4, 5])
        const expected = await Promise.all(
            documents.map((document) => engine.render(document)),
        )
        for (const [index, pdf] of expected.entries()) {
            expect(Buffer.compare(pdfOf(items[index]), pdf)).toBe(0)
        }
        expect(items[0]?.ok === true && items[0].pageCount).toBeGreaterThan(10)
    })

    test('reads the input only when a slot is free', async () => {
        const engine = await createEngine({ threads: 2 })
        const concurrency = 2
        const { state, documents } = counted(
            Array.from({ length: 12 }, (_, index) =>
                labelDocument(`document ${index}`),
            ),
        )
        const batch = engine.renderMany(documents, { concurrency })
        // Nothing happens before the first result is requested.
        await new Promise((resolve) => setTimeout(resolve, 20))
        expect(state.pulled).toBe(0)
        let consumed = 0
        for await (const item of batch) {
            consumed += 1
            expect(item.index).toBe(consumed - 1)
            expect(state.pulled).toBeLessThanOrEqual(consumed + concurrency)
            // A slow consumer: the batch does not read ahead meanwhile.
            await new Promise((resolve) => setTimeout(resolve, 5))
            expect(state.pulled).toBeLessThanOrEqual(consumed + concurrency)
        }
        expect(consumed).toBe(12)
        expect(state.closed).toBe(true)
    })

    test('a failed document yields its error and the batch goes on', async () => {
        const engine = await createEngine()
        const thrown = new Error('the component failed')
        function Broken(): never {
            throw thrown
        }
        const items = await collect(
            engine.renderMany([
                labelDocument('first'),
                brokenDocument(),
                <Document>
                    <Page>
                        <Broken />
                    </Page>
                </Document>,
                labelDocument('last'),
            ]),
        )
        expect(items.map((item) => [item.index, item.ok])).toEqual([
            [0, true],
            [1, false],
            [2, false],
            [3, true],
        ])
        const [, image, component] = items
        expect(image?.ok === false && image.error).toBeInstanceOf(
            RentnerPdfError,
        )
        expect(image).toMatchObject({
            error: { code: 'UNSUPPORTED_IMAGE', path: 'pages[0].children[0]' },
        })
        expect(component?.ok === false && component.error).toBe(thrown)
    })

    test('stopOnError throws the first error and cancels the rest', async () => {
        const engine = await createEngine({ threads: 2 })
        const { state, documents } = counted([
            labelDocument('first'),
            brokenDocument(),
            longDocument(4000),
            longDocument(4000),
            labelDocument('never read'),
        ])
        const rendered: number[] = []
        let error: unknown
        try {
            for await (const item of engine.renderMany(documents, {
                stopOnError: true,
                concurrency: 2,
            })) {
                // With `stopOnError: true` every yielded item rendered.
                rendered.push(item.pageCount)
            }
        } catch (caught) {
            error = caught
        }
        expect(error).toMatchObject({ code: 'UNSUPPORTED_IMAGE' })
        expect(rendered).toEqual([1])
        // Two execution slots and one reorder slot, plus the consumed result.
        expect(state.pulled).toBeLessThanOrEqual(4)
        expect(state.closed).toBe(true)
        // The long documents in progress were cancelled.
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)
    })

    test('takes async iterables', async () => {
        const engine = await createEngine({ threads: 2 })
        const items = await collect(engine.renderMany(slowDocuments(5)))
        expect(items.map((item) => item.index)).toEqual([0, 1, 2, 3, 4])
        expect(items.every((item) => item.ok)).toBe(true)
    })

    test('breaking out of the loop cancels the documents in progress and closes the input', async () => {
        const engine = await createEngine({ threads: 2 })
        const { state, documents } = counted([
            labelDocument('first'),
            ...Array.from({ length: 5 }, () => longDocument(4000)),
        ])
        for await (const item of engine.renderMany(documents, {
            concurrency: 3,
        })) {
            expect(item.index).toBe(0)
            break
        }
        expect(state.closed).toBe(true)
        expect(state.pulled).toBeLessThanOrEqual(6)
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)
    })

    test('an aborted signal ends the batch with ABORTED', async () => {
        const engine = await createEngine({ threads: 2 })
        const controller = new AbortController()
        const reason = new Error('client went away')
        const indices: number[] = []
        let error: unknown
        try {
            for await (const item of engine.renderMany(
                [
                    labelDocument('first'),
                    longDocument(4000),
                    longDocument(4000),
                ],
                { signal: controller.signal },
            )) {
                indices.push(item.index)
                controller.abort(reason)
            }
        } catch (caught) {
            error = caught
        }
        expect(indices).toEqual([0])
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'ABORTED', cause: reason })
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)

        const before = engine.renderMany([labelDocument('x')], {
            signal: AbortSignal.abort(),
        })
        await expect(collect(before)).rejects.toMatchObject({
            code: 'ABORTED',
        })
    })

    test('concurrency must be a positive integer', async () => {
        const engine = await createEngine()
        for (const concurrency of [0, -1, 1.5, Number.NaN]) {
            // eslint-disable-next-line no-await-in-loop -- one case at a time
            await expect(
                collect(engine.renderMany([], { concurrency })),
            ).rejects.toBeInstanceOf(RangeError)
        }
        expect(await collect(engine.renderMany([]))).toEqual([])
    })

    test('WebAssembly renders a batch one document at a time to the same bytes', async () => {
        const [native, wasm] = await Promise.all([
            createEngine({ backend: 'native' }),
            createEngine({ backend: 'wasm' }),
        ])
        const documents = [
            labelDocument('a'),
            longDocument(200),
            <Document>
                <Page>
                    <Text className="text-xl">JSX</Text>
                </Page>
            </Document>,
        ]
        const { state, documents: input } = counted(documents)
        let consumed = 0
        const fromWasm: Uint8Array[] = []
        for await (const item of wasm.renderMany(input)) {
            consumed += 1
            expect(state.pulled).toBeLessThanOrEqual(consumed + 1)
            fromWasm.push(pdfOf(item))
        }
        const fromNative = (await collect(native.renderMany(documents))).map(
            pdfOf,
        )
        expect(fromWasm).toHaveLength(3)
        for (const [index, pdf] of fromWasm.entries()) {
            expect(
                Buffer.compare(pdf, fromNative[index] ?? new Uint8Array()),
            ).toBe(0)
        }
    })
})
