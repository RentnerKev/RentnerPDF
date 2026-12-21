import { expect, test } from '@playwright/test'
import { createEngine, type Engine, type RenderProgress } from '@rentnerkev/pdf'
import { exportedPages, mergedPages } from '../src/checks/page-selections.ts'
import { openChecksPage, runCheck } from './worker-helpers.ts'

// The worker engine beyond rendering, as v1.3.1 added it: page export,
// merging and render progress through the worker protocol. The WebAssembly
// engine of the browser must write the same bytes as the native engine of
// the installed package in this process.

const a4 = { width: 595.28, height: 841.89 }
const turnedA4 = { width: a4.height, height: a4.width }
const stages = ['read', 'layout', 'write', 'finish', 'done']
/** The engine reports at most one update per stage in this interval. */
const progressIntervalMs = 100

/** Updates never go back, and the last one is `done` with every page. */
function expectInOrder(updates: readonly RenderProgress[], pages: number) {
    for (const [index, update] of updates.entries()) {
        expect(update.fraction).toBeGreaterThanOrEqual(0)
        expect(update.fraction).toBeLessThanOrEqual(1)
        const before = updates[index - 1]
        if (before === undefined) continue
        expect(stages.indexOf(update.stage)).toBeGreaterThanOrEqual(
            stages.indexOf(before.stage),
        )
        expect(update.fraction).toBeGreaterThanOrEqual(before.fraction)
    }
    expect(updates.at(-1)).toEqual({
        stage: 'done',
        page: pages,
        pages,
        fraction: 1,
    })
    expect(updates.filter(({ stage }) => stage === 'done')).toHaveLength(1)
}

let engine: Engine

test.beforeAll(async () => {
    engine = await createEngine()
})

test.afterAll(() => engine.close())

openChecksPage()

test('exports and merges pages with the bytes of the native engine', async ({
    page,
}) => {
    const result = await runCheck(page, 'pageWorkflows')
    expect(result.sizes).toEqual({
        source: [a4, a4],
        exported: [turnedA4, a4],
        merged: [turnedA4, a4, a4],
    })
    expect(result.invalid).toEqual({
        name: 'RentnerPdfError',
        code: 'INVALID_PAGE_SELECTION',
        path: 'pages[1]',
    })
    expect(result.unreadable).toEqual({
        name: 'RentnerPdfError',
        code: 'UNSUPPORTED_PDF',
        path: 'sources[1]',
    })

    expect(engine.backend).toBe('native')
    const source = Buffer.from(result.source, 'base64')
    const exported = Buffer.from(result.exported, 'base64')
    const native = await engine.exportPages(source, { pages: exportedPages })
    expect(Buffer.compare(native, exported)).toBe(0)
    const merged = await engine.mergePdfs([
        exported,
        { pdf: source, pages: mergedPages },
    ])
    expect(Buffer.compare(merged, Buffer.from(result.merged, 'base64'))).toBe(0)
})

test('reports the progress of a render and a preview in the worker', async ({
    page,
}) => {
    const { pageCount, samePdf, updates, preview, renderMs } = await runCheck(
        page,
        'renderProgress',
    )
    expect(samePdf).toBe(true)
    expect(pageCount).toBeGreaterThan(2)
    expectInOrder(updates, pageCount)
    for (const update of updates.filter(({ stage }) => stage === 'write'))
        expect(update.pages).toBe(pageCount)
    // A render that runs several intervals reports more than its end.
    if (renderMs > 4 * progressIntervalMs)
        expect(updates.length).toBeGreaterThan(1)
    expectInOrder(preview, 2)
})
