import { expect, test } from '@playwright/test'
import { openChecksPage, runCheck } from './worker-helpers.ts'

// The worker engine of the published package in a real browser: the
// WebAssembly engine in a module worker, the worker protocol, cancellation
// and the engine's lifecycle.

openChecksPage()

test('runs without cross-origin isolation', async ({ page }) => {
    expect(await runCheck(page, 'isolation')).toMatchObject({
        crossOriginIsolated: false,
    })
})

test('renders components, async data and context in the worker', async ({
    page,
}) => {
    const result = await runCheck(page, 'render')
    expect(result.backend).toBe('wasm')
    expect(result.version).toMatch(/^\d+\.\d+\.\d+/)
    expect(result.header).toBe('%PDF-')
    expect(result.pageCount).toBe(2)
    expect(result.warnings).toEqual([])
})

test('keeps the page running while the worker renders', async ({ page }) => {
    const { header, renderMs, ticks } = await runCheck(page, 'responsive')
    expect(header).toBe('%PDF-')
    // A blocked page would run no timer until the render ends.
    expect(ticks).toBeGreaterThanOrEqual(Math.floor(renderMs / 50))
})

test('engine errors from the worker become RentnerPdfErrors', async ({
    page,
}) => {
    expect(await runCheck(page, 'engineError')).toMatchObject({
        ok: false,
        name: 'RentnerPdfError',
        code: 'UNSUPPORTED_IMAGE',
    })
})

test('a signal cancels a queued render at once; the render in the worker completes', async ({
    page,
}) => {
    const { aborted, abortMs, busy } = await runCheck(page, 'cancelQueued')
    expect(aborted).toMatchObject({
        ok: false,
        code: 'ABORTED',
        cause: 'newer draft',
    })
    expect(abortMs).toBeLessThan(100)
    expect(busy).toBe('%PDF-')
})

test('a signal stops a component that waits for its data', async ({ page }) => {
    const { aborted, abortMs, after } = await runCheck(page, 'cancelEvaluation')
    expect(aborted).toMatchObject({ ok: false, code: 'ABORTED' })
    expect(abortMs).toBeLessThan(100)
    expect(after).toBe('%PDF-')
})

test('close() cancels the render in progress and later calls; a new engine works', async ({
    page,
}) => {
    const { pending, later, font, recreated } = await runCheck(
        page,
        'closeWhileRendering',
    )
    expect(pending).toMatchObject({ ok: false, code: 'ABORTED' })
    expect(later).toMatchObject({ ok: false, code: 'ENGINE_CLOSED' })
    expect(font).toMatchObject({ ok: false, code: 'ENGINE_CLOSED' })
    expect(recreated).toBe('%PDF-')
})

test('a worker that fails to load rejects createWorkerEngine()', async ({
    page,
}) => {
    const result = await runCheck(page, 'failingWorker')
    expect(result).toMatchObject({ ok: false })
    expect(result.ok ? '' : result.message).toContain('render worker failed')
})

test('assetBaseUrl loads the engine from a directory of the app', async ({
    page,
}) => {
    expect(await runCheck(page, 'assetDirectory')).toBe('%PDF-')
})

test('a wrong assetBaseUrl rejects createWorkerEngine()', async ({ page }) => {
    const result = await runCheck(page, 'missingAssets')
    expect(result).toMatchObject({ ok: false })
    expect(result.ok ? '' : result.message).toContain(
        'Cannot load the RentnerPDF WebAssembly engine',
    )
})

test('the caller’s font and image bytes stay usable', async ({ page }) => {
    expect(await runCheck(page, 'callerBuffers')).toEqual({
        header: '%PDF-',
        kept: true,
    })
})

test('wasmModule takes the module from @rentnerkev/pdf/wasm-binary?url', async ({
    page,
}) => {
    const { url, header } = await runCheck(page, 'wasmModuleUrl')
    expect(url).toMatch(/\.wasm$/)
    expect(header).toBe('%PDF-')
})

test('opens PDF bytes and direct layout, scales pages, and cancels render work', async ({
    page,
}) => {
    const result = await runCheck(page, 'viewer')
    expect(result).toMatchObject({
        pageCount: 1,
        callerKeptBytes: true,
        marker: true,
        aborted: { ok: false, code: 'ABORTED' },
        closed: { ok: false, code: 'ENGINE_CLOSED' },
        invalid: { ok: false, code: 'INVALID_DOCUMENT' },
        direct: { pageCount: 1, marker: true },
    })
    expect(result.pageSize.width).toBeCloseTo(595.28, 1)
    expect(result.pageSize.height).toBeCloseTo(841.89, 1)
    expect(result.rgbaBytes).toBe(
        result.visible.width * result.visible.height * 4,
    )
    expect(result.half.width * 2).toBeCloseTo(result.visible.width, -1)
    expect(result.half.height * 2).toBeCloseTo(result.visible.height, -1)
    expect(result.direct.width).toBeCloseTo(result.visible.width, -1)
    expect(result.direct.height).toBeCloseTo(result.visible.height, -1)
})
