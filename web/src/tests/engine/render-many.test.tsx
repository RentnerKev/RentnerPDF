// `Engine.renderMany`: input order, bounded admission (backpressure),
// per-document errors, `stopOnError`, cancellation and both backends.
import { describe, expect, test } from 'bun:test'
import { getEventListeners } from 'node:events'
import { internalsOf } from '../../engine/markup.ts'
import {
    type BatchResult,
    createEngine,
    Document,
    type DocumentInput,
    Page,
    type RenderInput,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import {
    brokenDocument,
    eventually,
    labelDocument,
    longDocument,
} from './batch-documents.ts'

const collect = async (
    batch: AsyncIterable<BatchResult>,
): Promise<BatchResult[]> => {
    const items: BatchResult[] = []
    for await (const item of batch) items.push(item)
    return items
}

/** A generator that counts how many documents were read from it. */
const counted = (documents: readonly RenderInput[]) => {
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
        // oxlint-disable-next-line no-await-in-loop -- a slow source, like a database cursor
        await new Promise((resolve) => setTimeout(resolve, 2))
        yield labelDocument(`async ${index}`)
    }
}

const pdfOf = (item: BatchResult | undefined): Uint8Array => {
    // oxlint-disable-next-line typescript/no-base-to-string -- any value describes the failure
    if (item?.ok !== true) throw new Error(`not rendered: ${String(item)}`)
    return item.pdf
}

describe('renderMany', () => {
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
        const Broken = (): never => {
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
        // At most two documents in progress besides the one consumed.
        expect(state.pulled).toBeLessThanOrEqual(3)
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
        expect(state.pulled).toBeLessThanOrEqual(4)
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
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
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
