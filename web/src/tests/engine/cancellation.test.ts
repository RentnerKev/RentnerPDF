// Cancellation (concurrency model): `signal` rejects a render at once with
// ABORTED, and the native engine stops working on it at its next page or
// paragraph, so no work outlives an aborted render.
import { describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import {
    createEngine,
    Document,
    Page,
    type PdfNode,
    RentnerPdfError,
    render,
} from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'
import {
    Document as ReactDocument,
    Page as ReactPage,
    renderToPdf,
    Table as ReactTable,
} from '../../react.ts'
import { eventually, labelDocument, longDocument } from './batch-documents.ts'

/** A component whose data never arrives. */
const Pending = (): Promise<PdfNode> => new Promise(() => undefined)

const settle = async (promise: Promise<unknown>): Promise<unknown> =>
    promise.then(
        () => undefined,
        (error: unknown) => error,
    )

describe('cancellation', () => {
    test('an aborted signal rejects before anything renders', async () => {
        const engine = await createEngine()
        const reason = new Error('the request was cancelled')
        const signal = AbortSignal.abort(reason)
        for (const run of [
            () => engine.render(labelDocument('x'), { signal }),
            () => engine.renderDetailed(labelDocument('x'), { signal }),
            () => render(labelDocument('x'), { signal }),
        ]) {
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            const error = await settle(run())
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toMatchObject({ code: 'ABORTED', cause: reason })
        }
        expect(() => engine.renderSync(labelDocument('x'), { signal })).toThrow(
            RentnerPdfError,
        )
        expect(engine.stats().rendersActive).toBe(0)
    })

    test('aborting a large render rejects at once and stops the engine soon after', async () => {
        const engine = await createEngine({ threads: 2 })
        const document = longDocument(20_000)
        const full = performance.now()
        await engine.render(document)
        const fullMs = performance.now() - full

        const controller = new AbortController()
        const rendering = settle(
            engine.render(document, { signal: controller.signal }),
        )
        expect(
            await eventually(() => engine.stats().rendersActive === 1, 2000),
        ).toBe(true)
        await new Promise((resolve) => setTimeout(resolve, 20))
        const aborted = performance.now()
        controller.abort()
        const error = await rendering
        const rejectedMs = performance.now() - aborted
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(rejectedMs).toBeLessThan(50)
        // The engine stops at its next page or paragraph: long before the
        // render would have ended.
        expect(
            await eventually(
                () => engine.stats().rendersActive === 0,
                fullMs / 2,
            ),
        ).toBe(true)
        // The engine is fine afterwards.
        expect(
            (await engine.render(labelDocument('after'))).length,
        ).toBeGreaterThan(0)
    })

    test('timeouts with AbortSignal.timeout', async () => {
        const engine = await createEngine({ threads: 1 })
        const error = await settle(
            engine.render(longDocument(20_000), {
                signal: AbortSignal.timeout(10),
            }),
        )
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)
    })

    test('a render waiting for a thread stops at once when aborted', async () => {
        const engine = await createEngine({ threads: 1 })
        const busy = engine.render(longDocument(6000))
        const controller = new AbortController()
        const queued = settle(
            engine.render(longDocument(6000), { signal: controller.signal }),
        )
        expect(
            await eventually(() => engine.stats().rendersQueued === 1, 2000),
        ).toBe(true)
        controller.abort()
        expect(await queued).toMatchObject({ code: 'ABORTED' })
        await busy
        // The aborted render leaves the queue when the thread takes it,
        // which can be a moment after the busy render has settled.
        expect(
            await eventually(() => {
                const { rendersActive, rendersQueued } = engine.stats()
                return rendersActive === 0 && rendersQueued === 0
            }, 2000),
        ).toBe(true)
    })

    test('a signal stops component evaluation before the engine renders', async () => {
        const engine = await createEngine()
        const element = jsx(Document, {
            children: jsx(Page, { children: jsx(Pending, {}) }),
        })
        for (const run of [
            (signal: AbortSignal) => engine.render(element, { signal }),
            (signal: AbortSignal) => engine.renderDetailed(element, { signal }),
        ]) {
            const pending = new AbortController()
            const rendering = settle(run(pending.signal))
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            await new Promise((resolve) => setTimeout(resolve, 5))
            pending.abort()
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            expect(await rendering).toMatchObject({ code: 'ABORTED' })
        }
        const timedOut = await settle(
            engine.render(element, { signal: AbortSignal.timeout(20) }),
        )
        expect(timedOut).toMatchObject({ code: 'ABORTED' })
        expect(engine.stats().rendersActive).toBe(0)
        await engine.close()
    })

    test('timeoutMs of the React path also stops the engine', async () => {
        const engine = await createEngine({ threads: 2 })
        // A data table is one element for React and seconds of work for the
        // engine, so the timeout falls into the engine's part on any machine
        // (20,000 Text elements could finish both parts within the timeout).
        const rows = Array.from({ length: 60_000 }, (_, index) => ({
            item: `Position ${index}`,
            amount: index * 137,
        }))
        const element = createElement(
            ReactDocument,
            null,
            createElement(
                ReactPage,
                null,
                createElement(ReactTable<(typeof rows)[number]>, {
                    data: rows,
                    columns: [
                        { key: 'item', header: 'Item' },
                        {
                            key: 'amount',
                            header: 'Amount',
                            align: 'right',
                            format: { minorUnits: 2 },
                        },
                    ],
                }),
            ),
        )
        const error = await settle(
            renderToPdf(element, { engine, timeoutMs: 300 }),
        )
        expect(error).toMatchObject({ code: 'ABORTED' })
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)
    })
})
