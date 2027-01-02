// Render progress (`RenderOptions.onProgress`): both backends report the
// stages in order and `done` last, at most every 100 ms besides new stages,
// and the PDF stays the same.
import { describe, expect, test } from 'bun:test'
import { createElement } from 'react'
import { createEngine, type Engine, type RenderProgress } from '../../index.ts'
import {
    PROGRESS_INTERVAL_MS,
    progressReporter,
    throttleProgress,
    withProgressEnd,
} from '../../engine/progress.ts'
import {
    Document as ReactDocument,
    Page as ReactPage,
    renderToPdf,
    Text as ReactText,
} from '../../react.ts'
import { settle } from '../settle.ts'
import { labelDocument, longDocument } from './batch-documents.ts'

const STAGES = ['read', 'layout', 'write', 'finish', 'done']

function engineOn(backend: 'native' | 'wasm'): Promise<Engine> {
    return createEngine({ backend })
}

/** Collects the updates of a render and when they arrived. */
function recorder() {
    const updates: RenderProgress[] = []
    const times: number[] = []
    function onProgress(progress: RenderProgress): void {
        updates.push(progress)
        times.push(performance.now())
    }
    return { updates, times, onProgress }
}

/** Updates never go back, and the last one is `done` with every page. */
function expectInOrder(updates: readonly RenderProgress[], pages?: number) {
    for (const [index, update] of updates.entries()) {
        expect(Object.isFrozen(update)).toBe(true)
        expect(update.fraction).toBeGreaterThanOrEqual(0)
        expect(update.fraction).toBeLessThanOrEqual(1)
        const before = updates[index - 1]
        if (before === undefined) continue
        expect(STAGES.indexOf(update.stage)).toBeGreaterThanOrEqual(
            STAGES.indexOf(before.stage),
        )
        expect(update.fraction).toBeGreaterThanOrEqual(before.fraction)
    }
    const last = updates.at(-1)
    expect(last).toMatchObject({ stage: 'done', fraction: 1 })
    if (pages !== undefined) expect(last).toMatchObject({ page: pages, pages })
    expect(updates.filter(({ stage }) => stage === 'done')).toHaveLength(1)
}

describe('throttleProgress', () => {
    test('passes nothing in the first interval but the end', () => {
        let now = 0
        const passed: number[][] = []
        const report = throttleProgress(
            (...update) => passed.push(update),
            () => now,
        )
        report(0, -1, -1, 0)
        now = 50
        report(1, -1, -1, 0.03)
        report(2, 1, 3, 0.5)
        report(4, 3, 3, 1)
        expect(passed).toEqual([[4, 3, 3, 1]])
    })

    test('passes a new stage at once and one update per interval', () => {
        let now = 0
        const passed: number[] = []
        const report = throttleProgress(
            (stage, page) => passed.push(stage * 100 + page),
            () => now,
        )
        report(0, -1, -1, 0)
        now = PROGRESS_INTERVAL_MS
        report(1, -1, -1, 0.1)
        now += 10
        report(1, 1, -1, 0.4)
        now += PROGRESS_INTERVAL_MS
        report(1, 2, -1, 0.42)
        now += 1
        report(2, 0, 2, 0.45)
        report(2, 1, 2, 0.7)
        report(4, 2, 2, 1)
        expect(passed).toEqual([99, 102, 200, 402])
    })

    test('leaves out what a render repeats after it starts again', () => {
        let now = 0
        const passed: number[] = []
        const report = throttleProgress(
            (_stage, _page, _pages, fraction) => passed.push(fraction),
            () => now,
        )
        for (const [stage, fraction] of [
            [0, 0],
            [1, 0.3],
            [0, 0],
            [1, 0.1],
            [1, 0.35],
            [2, 0.5],
            [4, 1],
        ] as const) {
            report(stage, -1, -1, fraction)
            now += PROGRESS_INTERVAL_MS
        }
        expect(passed).toEqual([0.3, 0.35, 0.5, 1])
    })
})

describe('progressReporter', () => {
    test('turns the numbers into frozen updates and ignores unknown stages', () => {
        const { updates, onProgress } = recorder()
        const reporter = progressReporter(onProgress)
        reporter?.report(0, -1, -1, 0)
        reporter?.report(9, 1, 1, 0.5)
        reporter?.report(2, 4, 134, 0.6)
        reporter?.finish()
        expect(updates).toEqual([
            { stage: 'read', fraction: 0 },
            { stage: 'write', page: 4, pages: 134, fraction: 0.6 },
            { stage: 'done', page: 134, pages: 134, fraction: 1 },
        ])
        expect(updates.every((update) => Object.isFrozen(update))).toBe(true)
    })

    test('reports `done` once, with the page count of the result', () => {
        const { updates, onProgress } = recorder()
        const reporter = progressReporter(onProgress)
        reporter?.finish(3)
        reporter?.finish(3)
        reporter?.report(4, 3, 3, 1)
        expect(updates).toEqual([
            { stage: 'done', page: 3, pages: 3, fraction: 1 },
        ])
    })

    test('a callback that throws gets no further updates and fails the end', () => {
        const thrown = new Error('the progress bar is gone')
        let calls = 0
        const reporter = progressReporter(() => {
            calls += 1
            throw thrown
        })
        reporter?.report(0, -1, -1, 0)
        reporter?.report(1, -1, -1, 0.1)
        expect(calls).toBe(1)
        expect(() => reporter?.finish()).toThrow(thrown)
    })

    test('a render that fails after the callback threw fails with its error', async () => {
        const thrown = new Error('the progress bar is gone')
        const throwing = progressReporter(() => {
            throw thrown
        })
        throwing?.report(1, -1, -1, 0.1)
        const tooLong = new Error('too many pages')
        expect(
            await settle(withProgressEnd(Promise.reject(tooLong), throwing)),
        ).toBe(thrown)
        // Otherwise the render's error stays, and a failed render is not
        // `done`.
        const { updates, onProgress } = recorder()
        const quiet = progressReporter(onProgress)
        expect(
            await settle(withProgressEnd(Promise.reject(tooLong), quiet)),
        ).toBe(tooLong)
        expect(updates).toEqual([])
        expect(await withProgressEnd(Promise.resolve('pdf'), undefined)).toBe(
            'pdf',
        )
    })

    test('reports nothing once the render was aborted', () => {
        const { updates, onProgress } = recorder()
        const controller = new AbortController()
        const reporter = progressReporter(onProgress, controller.signal)
        reporter?.report(0, -1, -1, 0)
        controller.abort()
        reporter?.report(1, -1, -1, 0.1)
        expect(updates).toHaveLength(1)
    })

    test('only takes a function', () => {
        expect(progressReporter(undefined)).toBeUndefined()
        expect(() =>
            progressReporter('later' as unknown as () => void),
        ).toThrow(TypeError)
    })
})

for (const backend of ['native', 'wasm'] as const) {
    describe(`render progress on ${backend}`, () => {
        test('a large render reports its stages and pages, and the same PDF', async () => {
            const pdfEngine = await engineOn(backend)
            const document = longDocument(6000)
            const plain = await pdfEngine.renderDetailed(document)
            const { updates, times, onProgress } = recorder()
            const started = performance.now()
            const reported = await pdfEngine.renderDetailed(document, {
                onProgress,
            })
            const elapsed = performance.now() - started
            expect(Buffer.from(reported.pdf).equals(plain.pdf)).toBe(true)
            expectInOrder(updates, reported.pageCount)
            // Each update came while the render ran, the last one before
            // its promise settled.
            expect(times.every((time) => time >= started)).toBe(true)
            // At most one update per interval and stage: no flood of the
            // event loop, however many pages.
            expect(updates.length).toBeLessThanOrEqual(
                Math.ceil(elapsed / PROGRESS_INTERVAL_MS) + STAGES.length,
            )
            if (elapsed > 4 * PROGRESS_INTERVAL_MS) {
                expect(updates.length).toBeGreaterThan(1)
            }
            const written = updates.filter(({ stage }) => stage === 'write')
            for (const update of written) {
                expect(update.pages).toBe(reported.pageCount)
            }
            await pdfEngine.close()
        })

        test('a small render only reports its end', async () => {
            const pdfEngine = await engineOn(backend)
            const { updates, onProgress } = recorder()
            const started = performance.now()
            const pdf = await pdfEngine.render(labelDocument('small'), {
                onProgress,
            })
            const elapsed = performance.now() - started
            expect(pdf.length).toBeGreaterThan(0)
            expect(updates.at(-1)).toEqual({
                stage: 'done',
                page: 1,
                pages: 1,
                fraction: 1,
            })
            // Within the first interval, nothing but the end.
            if (elapsed < PROGRESS_INTERVAL_MS) {
                expect(updates).toHaveLength(1)
            }
            await pdfEngine.close()
        })

        test('previews, streams and React renders report their end', async () => {
            const pdfEngine = await engineOn(backend)
            const preview = recorder()
            await pdfEngine.renderPreview(labelDocument('preview'), {
                onProgress: preview.onProgress,
            })
            expectInOrder(preview.updates, 1)

            const stream = recorder()
            const response = new Response(
                pdfEngine.renderToStream(labelDocument('stream'), {
                    onProgress: stream.onProgress,
                }),
            )
            expect((await response.bytes()).length).toBeGreaterThan(0)
            expectInOrder(stream.updates, 1)

            const react = recorder()
            await renderToPdf(
                createElement(
                    ReactDocument,
                    null,
                    createElement(
                        ReactPage,
                        null,
                        createElement(ReactText, null, 'React'),
                    ),
                ),
                { engine: pdfEngine, onProgress: react.onProgress },
            )
            expectInOrder(react.updates, 1)
            await pdfEngine.close()
        })

        test('a batch reports the progress of each document', async () => {
            const pdfEngine = await engineOn(backend)
            const updates: (RenderProgress & { index: number })[] = []
            const results = []
            for await (const result of pdfEngine.renderMany(
                [labelDocument('a'), labelDocument('b'), labelDocument('c')],
                { onProgress: (progress) => updates.push(progress) },
            )) {
                results.push(result)
            }
            expect(results.every(({ ok }) => ok)).toBe(true)
            expect(
                updates
                    .filter(({ stage }) => stage === 'done')
                    .map(({ index }) => index)
                    .toSorted((left, right) => left - right),
            ).toEqual([0, 1, 2])
            for (const update of updates) {
                expect(Object.isFrozen(update)).toBe(true)
            }
            await pdfEngine.close()
        })

        test('a callback that throws fails only its document of a batch', async () => {
            const pdfEngine = await engineOn(backend)
            const thrown = new Error('the toast was dismissed')
            const results = []
            for await (const result of pdfEngine.renderMany(
                [labelDocument('a'), labelDocument('b'), labelDocument('c')],
                {
                    onProgress: ({ index }) => {
                        if (index === 1) throw thrown
                    },
                },
            )) {
                results.push(result.ok ? 'ok' : result.error)
            }
            expect(results).toEqual(['ok', thrown, 'ok'])
            await pdfEngine.close()
        })

        test('a callback that throws fails the render with its error', async () => {
            const pdfEngine = await engineOn(backend)
            const thrown = new Error('the toast was dismissed')
            let calls = 0
            const error = await settle(
                pdfEngine.render(labelDocument('x'), {
                    onProgress: () => {
                        calls += 1
                        throw thrown
                    },
                }),
            )
            expect(error).toBe(thrown)
            expect(calls).toBe(1)
            // The engine renders on.
            const { updates, onProgress } = recorder()
            await pdfEngine.render(labelDocument('y'), { onProgress })
            expectInOrder(updates, 1)
            await pdfEngine.close()
        })

        test('failed, aborted and synchronous renders do not report `done`', async () => {
            const pdfEngine = await engineOn(backend)
            const { updates, onProgress } = recorder()
            const failed = await settle(
                pdfEngine.render(
                    { pages: [{ children: [{ t: 'nope' }] }] } as never,
                    { onProgress },
                ),
            )
            expect(failed).toMatchObject({ code: 'INVALID_DOCUMENT' })
            const aborted = await settle(
                pdfEngine.render(labelDocument('x'), {
                    onProgress,
                    signal: AbortSignal.abort(),
                }),
            )
            expect(aborted).toMatchObject({ code: 'ABORTED' })
            pdfEngine.renderSync(labelDocument('x'), { onProgress })
            expect(updates.filter(({ stage }) => stage === 'done')).toEqual([])
            await pdfEngine.close()
        })
    })
}
