// `createEngine` options of Phase 4: threads, the shaped-run cache, resource
// limits and `stats()`, on both backends.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    type DocumentInput,
    type EngineOptions,
    RentnerPdfError,
} from '../../index.ts'
import { engineNumbers } from '../../engine/options.ts'
import { assetBudgetCases } from './asset-budgets.ts'
import { labelDocument, longDocument } from './batch-documents.ts'

const settle = async (promise: Promise<unknown>): Promise<unknown> =>
    promise.then(
        () => undefined,
        (error: unknown) => error,
    )

const twoPages: DocumentInput = {
    pages: [
        { children: [{ t: 'text', text: 'one' }] },
        { children: [{ t: 'text', text: 'two' }] },
    ],
}

const manyClasses: DocumentInput = {
    pages: [
        {
            children: [
                {
                    t: 'text',
                    className: Array.from({ length: 600 }, () => 'p-1').join(
                        ' ',
                    ),
                    text: 'x',
                },
            ],
        },
    ],
}

describe('threads', () => {
    test('a native engine has the threads it was given', async () => {
        expect((await createEngine({ threads: 3 })).threads).toBe(3)
        expect(
            (await createEngine({ threads: 'auto' })).threads,
        ).toBeGreaterThan(0)
        // WebAssembly renders on the calling thread.
        expect(
            (await createEngine({ backend: 'wasm', threads: 8 })).threads,
        ).toBe(1)
    })

    test('the thread count does not change the bytes', async () => {
        const document = longDocument(1500)
        const [one, four] = await Promise.all([
            createEngine({ threads: 1 }),
            createEngine({ threads: 4 }),
        ])
        const [a, b] = await Promise.all([
            one.render(document),
            four.render(document),
        ])
        expect(Buffer.compare(a, b)).toBe(0)
    })

    test('threads must be auto or an integer from 1 to 1024', async () => {
        for (const threads of [0, -1, 1.5, 1025, Number.NaN]) {
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            await expect(createEngine({ threads })).rejects.toBeInstanceOf(
                RangeError,
            )
        }
    })
})

describe('shaped-run cache', () => {
    test('repeated renders take their runs from the cache with the same bytes', async () => {
        const engine = await createEngine()
        const document = longDocument(600)
        const first = await engine.render(document)
        // Runs are cached from their second occurrence: the second render
        // caches what the first one saw, the third finds every run.
        const second = await engine.render(document)
        const warm = engine.stats()
        expect(warm.shapedRuns).toBeGreaterThan(0)
        const third = await engine.render(document)
        const hot = engine.stats()
        expect(Buffer.compare(first, second)).toBe(0)
        expect(Buffer.compare(first, third)).toBe(0)
        expect(hot.shapedRunMisses).toBe(warm.shapedRunMisses)
        expect(hot.shapedRunHits).toBeGreaterThan(warm.shapedRunHits)

        const uncached = await createEngine({ cache: { shapedRunsMax: 0 } })
        expect(Buffer.compare(await uncached.render(document), first)).toBe(0)
        expect(uncached.stats()).toMatchObject({
            shapedRuns: 0,
            shapedRunHits: 0,
        })
    })

    test('stats have the same shape on both backends', async () => {
        for (const backend of ['native', 'wasm'] as const) {
            // oxlint-disable-next-line no-await-in-loop -- one backend at a time
            const engine = await createEngine({ backend })
            // oxlint-disable-next-line no-await-in-loop -- one backend at a time
            await engine.render(labelDocument('stats'))
            // A run is cached from its second occurrence.
            // oxlint-disable-next-line no-await-in-loop -- one backend at a time
            await engine.render(labelDocument('stats'))
            const stats = engine.stats()
            expect(Object.keys(stats).toSorted()).toEqual([
                'imageCacheBytes',
                'rendersActive',
                'rendersQueued',
                'shapedRunHits',
                'shapedRunMisses',
                'shapedRuns',
            ])
            expect(stats.shapedRuns).toBeGreaterThan(0)
            expect(stats.rendersActive).toBe(0)
        }
    })

    test('cache sizes must be integers up to 4 GiB', async () => {
        for (const shapedRunsMax of [-1, 0.5, 2 ** 32]) {
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            await expect(
                createEngine({ cache: { shapedRunsMax } }),
            ).rejects.toBeInstanceOf(RangeError)
        }
    })
})

describe('limits', () => {
    for (const backend of ['native', 'wasm'] as const) {
        for (const { name, input, limits, path } of assetBudgetCases) {
            test(`${name} limits reach the ${backend} engine`, async () => {
                const limited = await createEngine({ backend, limits })
                const unlimited = await createEngine({
                    backend,
                    limits: 'unlimited',
                })
                try {
                    expect(await settle(limited.render(input))).toMatchObject({
                        code: 'LIMIT_EXCEEDED',
                        path,
                    })
                    expect(
                        (await unlimited.render(input)).byteLength,
                    ).toBeGreaterThan(0)
                } finally {
                    await Promise.all([limited.close(), unlimited.close()])
                }
            })
        }

        test(`limits apply to every document (${backend})`, async () => {
            const engine = await createEngine({
                backend,
                limits: { maxPages: 1, maxTextBytes: 8 },
            })
            expect(await settle(engine.render(twoPages))).toMatchObject({
                code: 'LIMIT_EXCEEDED',
            })
            const text = await settle(engine.render(labelDocument('123456789')))
            expect(text).toBeInstanceOf(RentnerPdfError)
            expect(text).toMatchObject({
                code: 'LIMIT_EXCEEDED',
                path: 'pages[0].children[0]',
            })
            expect(
                (await engine.render(labelDocument('12345678'))).length,
            ).toBeGreaterThan(0)
        })

        test(`unlimited lifts the limits (${backend})`, async () => {
            const limited = await createEngine({ backend })
            expect(await settle(limited.render(manyClasses))).toMatchObject({
                code: 'LIMIT_EXCEEDED',
            })
            const unlimited = await createEngine({
                backend,
                limits: 'unlimited',
            })
            expect(
                (await unlimited.render(manyClasses)).length,
            ).toBeGreaterThan(0)
            const lifted = await createEngine({
                backend,
                limits: { maxClasses: Number.POSITIVE_INFINITY },
            })
            expect((await lifted.render(manyClasses)).length).toBeGreaterThan(0)
        })
    }

    test('unlimited also lifts the asset budgets sent to the bindings', () => {
        expect(engineNumbers({ limits: 'unlimited' }).limits).toMatchObject({
            maxTotalImagePixels: Number.POSITIVE_INFINITY,
            maxLetterheadParseBytes: Number.POSITIVE_INFINITY,
        })
    })

    test('a font beyond maxFontBytes fails the engine', async () => {
        const error = await settle(
            createEngine({ limits: { maxFontBytes: 1000 } }),
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'LIMIT_EXCEEDED' })
    })

    test('unknown limits and invalid values are refused', async () => {
        const unknown = { limits: { maxPagez: 1 } } as unknown as EngineOptions
        await expect(createEngine(unknown)).rejects.toBeInstanceOf(TypeError)
        for (const maxPages of [-1, 1.5, Number.NaN]) {
            // oxlint-disable-next-line no-await-in-loop -- one case at a time
            await expect(
                createEngine({ limits: { maxPages } }),
            ).rejects.toBeInstanceOf(RangeError)
        }
        const wrong = { limits: 'none' } as unknown as EngineOptions
        await expect(createEngine(wrong)).rejects.toBeInstanceOf(TypeError)
    })
})
