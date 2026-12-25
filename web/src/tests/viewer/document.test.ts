import { describe, expect, mock, test } from 'bun:test'
import type { XmlInvoiceReadLimits } from '../../invoice/Types/xml-invoice-reader.types.ts'
import { createDocument } from '../../viewer/document.ts'
import {
    invoiceReader,
    prepareWriter,
    renderPageView,
    retireDocument,
} from '../../viewer/internal-document.ts'
import type { InternalViewerDocument } from '../../viewer/Types/document.types.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
    ViewerFileRequest,
} from '../../viewer/Types/protocol.types.ts'
import { openPdf, type PdfPageFrame } from '../../viewer.ts'

const sizes = new Float64Array([100, 200, 300, 400, 500, 600])
const invoiceWasm = new URL('https://example.test/rentnerpdf_invoice.wasm')
function frame(value: number): PdfPageFrame {
    return {
        width: 1,
        height: 1,
        rgba: new Uint8ClampedArray([value, 0, 0, 255]),
    }
}

function fixture(cacheBytes = 8) {
    const render = mock(
        (
            index: number,
            _scale: number,
            _kind?: PdfPageKind,
        ): Promise<PdfPageFrame | PdfPageBitmap> =>
            Promise.resolve(frame(index + 1)),
    )
    const renderer = {
        render,
        encrypted: false,
        pageTime: 0,
        outline: mock(() =>
            Promise.resolve([{ title: 'Page one', page: 0, children: [] }]),
        ),
        content: mock((_index: number) =>
            Promise.resolve({
                text: [
                    { text: 'Invoice', x: 10, y: 15, width: 32, height: 10 },
                ],
                links: [],
                fields: [],
            }),
        ),
        invoice: mock(() => Promise.resolve(undefined)),
        readInvoice: mock(
            (
                _xml: Uint8Array | string,
                _limits: XmlInvoiceReadLimits,
                _validate?: boolean,
            ) => Promise.resolve('{"status":"unsupported"}'),
        ),
        file: mock((_request: ViewerFileRequest) =>
            Promise.resolve(new Blob(['PDF'])),
        ),
        prepareWriter: mock(() => {}),
        interrupt: mock(() => {}),
        close: mock(() => {}),
    }
    return {
        pdf: createDocument(renderer, sizes, cacheBytes, invoiceWasm),
        renderer,
    }
}

/** Waits until the document has stopped its worker, which gets some time. */
async function workerStop({
    interrupt,
}: ReturnType<typeof fixture>['renderer']): Promise<void> {
    // eslint-disable-next-line no-await-in-loop -- Polls the mock.
    while (interrupt.mock.calls.length === 0) await Bun.sleep(1)
}

describe('PDF viewer', () => {
    test('validates page index, scale and cache size before any worker operation', async () => {
        const { pdf, renderer } = fixture()
        expect(pdf.pageCount).toBe(3)
        expect(pdf.getPageSize(1)).toEqual({ width: 300, height: 400 })
        for (const index of [-1, 0.1, 3, NaN]) {
            expect(() => pdf.getPageSize(index)).toThrow(RangeError)
        }
        await expect(pdf.renderPage(3)).rejects.toThrow(RangeError)
        await expect(pdf.renderPage(0, { scale: Infinity })).rejects.toThrow(
            RangeError,
        )
        await expect(pdf.renderPage(0, { scale: 0 })).rejects.toThrow(
            RangeError,
        )
        await expect(
            openPdf(new ArrayBuffer(4), { cacheBytes: -1 }),
        ).rejects.toThrow(RangeError)
        await expect(openPdf(new Uint8Array())).rejects.toMatchObject({
            code: 'INVALID_DOCUMENT',
        })
        await expect(
            openPdf(new ArrayBuffer(4), { signal: AbortSignal.abort() }),
        ).rejects.toMatchObject({ code: 'ABORTED' })
        expect(renderer.render).not.toHaveBeenCalled()
    })

    test('renders visible pages first and removes cancelled work from the queue', async () => {
        const { pdf, renderer } = fixture()
        const controller = new AbortController()
        const background = pdf.renderPage(0, { priority: 'background' })
        const stale = pdf.renderPage(1, { signal: controller.signal })
        const visible = pdf.renderPage(2)
        controller.abort()
        await expect(stale).rejects.toMatchObject({ code: 'ABORTED' })
        await Promise.all([visible, background])
        expect(renderer.render.mock.calls).toEqual([
            [2, 1],
            [0, 1],
        ])
        expect(renderer.interrupt).not.toHaveBeenCalled()
    })

    test('finishes a download before a newer revision closes the document', async () => {
        const { pdf, renderer } = fixture()
        const file = Promise.withResolvers<Blob>()
        renderer.file.mockImplementationOnce(() => file.promise)
        const download = pdf.getPdfBlob()
        const { [retireDocument]: retire } = pdf as InternalViewerDocument
        retire!()
        await Promise.resolve()
        expect(renderer.close).not.toHaveBeenCalled()
        file.resolve(new Blob(['PDF']))
        expect(await (await download).text()).toBe('PDF')
        expect(renderer.close).toHaveBeenCalledTimes(1)

        const idle = fixture()
        ;(idle.pdf as InternalViewerDocument)[retireDocument]!()
        expect(idle.renderer.close).toHaveBeenCalledTimes(1)
    })

    test('loads what saves annotations as long as it is open', () => {
        const { pdf, renderer } = fixture()
        const { [prepareWriter]: prepare } = pdf as InternalViewerDocument
        prepare!()
        pdf.close()
        prepare!()
        expect(renderer.prepareWriter).toHaveBeenCalledTimes(1)
    })

    test('cancels an active zoom, ignores its stale reply and keeps the new scale usable', async () => {
        const { pdf, renderer } = fixture()
        const stale = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => stale.promise)
        const controller = new AbortController()
        const old = pdf.renderPage(0, { signal: controller.signal })
        await Promise.resolve()
        const next = pdf.renderPage(0, { scale: 2 })
        controller.abort()
        await expect(old).rejects.toMatchObject({ code: 'ABORTED' })
        expect((await next).rgba[0]).toBe(1)
        stale.resolve(frame(99))
        expect((await pdf.renderPage(0)).rgba[0]).toBe(1)
        expect(renderer.render.mock.calls).toEqual([
            [0, 1],
            [0, 2],
            [0, 1],
        ])
        expect(renderer.interrupt).toHaveBeenCalledTimes(1)
    })

    test('preempts active background work without settling its original request twice', async () => {
        const { pdf, renderer } = fixture()
        const stale = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => stale.promise)
        const background = pdf.renderPage(0, { priority: 'background' })
        await Promise.resolve()
        const visible = pdf.renderPage(1)
        expect((await visible).rgba[0]).toBe(2)
        stale.resolve(frame(99))
        expect((await background).rgba[0]).toBe(1)
        expect(renderer.interrupt).toHaveBeenCalledTimes(1)
        expect(renderer.render.mock.calls).toEqual([
            [0, 1],
            [1, 1],
            [0, 1],
        ])
    })

    test('lets short background work finish before a visible page', async () => {
        const { pdf, renderer } = fixture()
        const pending = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => pending.promise)
        const background = pdf.renderPage(0, { priority: 'background' })
        await Promise.resolve()
        const visible = pdf.renderPage(1)
        const later = pdf.renderPage(2, { priority: 'background' })
        pending.resolve(frame(7))
        expect((await background).rgba[0]).toBe(7)
        expect((await visible).rgba[0]).toBe(2)
        await later
        await Bun.sleep(40)
        expect(renderer.interrupt).not.toHaveBeenCalled()
        expect(renderer.render.mock.calls.map(([index]) => index)).toEqual([
            0, 1, 2,
        ])
    })

    test('keeps the worker when a cancelled page is about to finish', async () => {
        const { pdf, renderer } = fixture()
        const pending = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => pending.promise)
        const controller = new AbortController()
        const old = pdf.renderPage(0, { signal: controller.signal })
        await Promise.resolve()
        const next = pdf.renderPage(1)
        controller.abort()
        // The caller hears of it at once, and not when the worker is done.
        await expect(old).rejects.toMatchObject({ code: 'ABORTED' })
        expect(renderer.render).toHaveBeenCalledTimes(1)
        pending.resolve(frame(7))
        expect((await next).rgba[0]).toBe(2)
        // What the worker has drawn anyway serves the next request.
        expect((await pdf.renderPage(0)).rgba[0]).toBe(7)
        await Bun.sleep(40)
        expect(renderer.interrupt).not.toHaveBeenCalled()
        expect(renderer.render).toHaveBeenCalledTimes(2)
    })

    test('hands a cancelled page that is still drawn to a new request', async () => {
        const { pdf, renderer } = fixture()
        const pending = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => pending.promise)
        const controller = new AbortController()
        const old = pdf.renderPage(0, { signal: controller.signal })
        await Promise.resolve()
        controller.abort()
        await expect(old).rejects.toMatchObject({ code: 'ABORTED' })
        const again = pdf.renderPage(0)
        // Somebody waits for the page again, so it may take its time.
        await Bun.sleep(40)
        expect(renderer.interrupt).not.toHaveBeenCalled()
        pending.resolve(frame(7))
        expect((await again).rgba[0]).toBe(7)
        expect(renderer.render).toHaveBeenCalledTimes(1)
    })

    test('stops a cancelled operation that takes long even if nothing waits', async () => {
        const { pdf, renderer } = fixture()
        renderer.file.mockImplementationOnce(
            () => Promise.withResolvers<Blob>().promise,
        )
        const controller = new AbortController()
        const file = pdf.getPdfBlob({ signal: controller.signal })
        await Promise.resolve()
        controller.abort()
        await expect(file).rejects.toMatchObject({ code: 'ABORTED' })
        await workerStop(renderer)
        expect((await pdf.renderPage(0)).rgba[0]).toBe(1)
        expect(renderer.interrupt).toHaveBeenCalledTimes(1)
    })

    test('does not stop background work for a visible page that was cancelled', async () => {
        const { pdf, renderer } = fixture()
        const pending = Promise.withResolvers<PdfPageFrame>()
        renderer.render.mockImplementationOnce(() => pending.promise)
        const background = pdf.renderPage(0, { priority: 'background' })
        await Promise.resolve()
        const controller = new AbortController()
        const visible = pdf.renderPage(1, { signal: controller.signal })
        controller.abort()
        await expect(visible).rejects.toMatchObject({ code: 'ABORTED' })
        await Bun.sleep(40)
        expect(renderer.interrupt).not.toHaveBeenCalled()
        pending.resolve(frame(7))
        expect((await background).rgba[0]).toBe(7)
        expect(renderer.render).toHaveBeenCalledTimes(1)
    })

    test('returns to the visible page when a background page loses its visible request', async () => {
        const { pdf, renderer } = fixture()
        renderer.render.mockImplementationOnce(
            () => Promise.withResolvers<PdfPageFrame>().promise,
        )
        const background = pdf.renderPage(0, { priority: 'background' })
        await Promise.resolve()
        const visible = pdf.renderPage(1)
        const controller = new AbortController()
        const promoted = pdf.renderPage(0, { signal: controller.signal })
        // Meanwhile, the page in the worker is a visible one as well.
        await Bun.sleep(40)
        expect(renderer.interrupt).not.toHaveBeenCalled()
        controller.abort()
        await expect(promoted).rejects.toMatchObject({ code: 'ABORTED' })
        expect((await visible).rgba[0]).toBe(2)
        expect((await background).rgba[0]).toBe(1)
        expect(renderer.interrupt).toHaveBeenCalledTimes(1)
        expect(renderer.render.mock.calls.map(([index]) => index)).toEqual([
            0, 1, 0,
        ])
    })

    test('does not wait for a cancelled page where pages take long', async () => {
        const { pdf, renderer } = fixture()
        renderer.pageTime = 40
        renderer.render.mockImplementationOnce(
            () => Promise.withResolvers<PdfPageFrame>().promise,
        )
        const controller = new AbortController()
        const old = pdf.renderPage(1, { signal: controller.signal })
        await Promise.resolve()
        controller.abort()
        await expect(old).rejects.toMatchObject({ code: 'ABORTED' })
        // Any other page would get 25 ms from its start.
        await Bun.sleep(5)
        expect(renderer.interrupt).toHaveBeenCalledTimes(1)
    })

    test('evicts the least recently used scale by byte budget and protects cached pixels', async () => {
        const { pdf, renderer } = fixture()
        const first = await pdf.renderPage(0)
        first.rgba.fill(0)
        await pdf.renderPage(1)
        const hit = await pdf.renderPage(0)
        expect(hit.rgba[0]).toBe(1)
        structuredClone(hit.rgba, { transfer: [hit.rgba.buffer] })
        await pdf.renderPage(1, { scale: 2 })
        expect((await pdf.renderPage(0)).rgba[0]).toBe(1)
        await pdf.renderPage(1)
        expect(renderer.render.mock.calls).toEqual([
            [0, 1],
            [1, 1],
            [1, 2],
            [1, 1],
        ])
        await expect(
            pdf.renderPage(1, { signal: AbortSignal.abort() }),
        ).rejects.toMatchObject({ code: 'ABORTED' })
    })

    test('keeps coalesced public pixels independent of the canvas view without a cache', async () => {
        const { pdf, renderer } = fixture(0)
        const view = (pdf as InternalViewerDocument)[renderPageView]!
        const [publicFrame, canvasFrame] = await Promise.all([
            pdf.renderPage(0),
            view(0),
        ])
        structuredClone(publicFrame.rgba, {
            transfer: [publicFrame.rgba.buffer],
        })
        expect(canvasFrame.rgba[0]).toBe(1)
        expect(renderer.render).toHaveBeenCalledTimes(1)
        pdf.close()
    })

    test('shares bitmaps with the canvas view and closes them', async () => {
        const { pdf, renderer } = fixture()
        const closed: number[] = []
        renderer.render.mockImplementation(async (index, _scale, kind) =>
            kind === 'bitmap'
                ? {
                      width: 1,
                      height: 1,
                      bitmap: { close: () => closed.push(index) },
                  }
                : frame(index + 1),
        )
        const view = (pdf as InternalViewerDocument)[renderPageView]!
        const options = { kind: 'bitmap' } as const
        const first = await view(0, options)
        expect(await view(0, options)).toBe(first)
        // The caller of the public function owns its pixels.
        expect((await pdf.renderPage(0)).rgba[0]).toBe(1)
        expect(renderer.render.mock.calls).toEqual([
            [0, 1, 'bitmap'],
            [0, 1, undefined],
        ])

        // Both count in the 8 bytes of the cache, so the bitmap has to go.
        await view(1, options)
        expect(closed).toEqual([])
        await Bun.sleep(1)
        expect(closed).toEqual([0])
        pdf.close()
        await Bun.sleep(1)
        expect(closed).toEqual([0, 1])
    })

    test('closes a bitmap that it cannot keep once the canvas has it', async () => {
        const { pdf, renderer } = fixture(3)
        const close = mock(() => {})
        renderer.render.mockResolvedValue({
            width: 1,
            height: 1,
            bitmap: { close },
        })
        const view = (pdf as InternalViewerDocument)[renderPageView]!
        await view(0, { kind: 'bitmap' })
        expect(close).not.toHaveBeenCalled()
        await Bun.sleep(1)
        expect(close).toHaveBeenCalledTimes(1)
        pdf.close()
    })

    test('skips oversized frames, retries a failed page and drains pending work on close', async () => {
        const { pdf, renderer } = fixture(3)
        renderer.render.mockRejectedValueOnce(new Error('unsupported'))
        await expect(pdf.renderPage(0)).rejects.toThrow('unsupported')
        await pdf.renderPage(0)
        await pdf.renderPage(0)
        expect(renderer.render).toHaveBeenCalledTimes(3)
        const results = Promise.allSettled([
            pdf.renderPage(1),
            pdf.renderPage(2),
        ])
        await Promise.resolve()
        pdf.close()
        pdf.close()
        expect(await results).toMatchObject([
            { status: 'rejected', reason: { code: 'ABORTED' } },
            { status: 'rejected', reason: { code: 'ABORTED' } },
        ])
        await expect(pdf.renderPage(0)).rejects.toMatchObject({
            code: 'ENGINE_CLOSED',
        })
        expect(renderer.render).toHaveBeenCalledTimes(4)
        expect(renderer.close).toHaveBeenCalledTimes(1)
    })
})

test('reads invoice XML in the worker in turn with other work', async () => {
    const { pdf, renderer } = fixture()
    const reader = (pdf as InternalViewerDocument)[invoiceReader]!
    expect(reader.wasm).toBe(invoiceWasm)
    const limits = {
        maxInputBytes: 64,
        maxDepth: 2,
        maxElements: 3,
        maxAttributes: 4,
    }
    const pixels = Promise.withResolvers<PdfPageFrame>()
    renderer.render.mockImplementationOnce(() => pixels.promise)
    const page = pdf.renderPage(0)
    const reading = reader.read('<a/>', limits)
    await Promise.resolve()
    expect(renderer.readInvoice).not.toHaveBeenCalled()
    pixels.resolve(frame(1))
    await page
    expect(await reading).toBe('{"status":"unsupported"}')
    expect(renderer.readInvoice.mock.calls).toEqual([['<a/>', limits]])
    // The same worker validates with the same module.
    expect(await reader.read('<v/>', limits, { validate: true })).toBe(
        '{"status":"unsupported"}',
    )
    expect(renderer.readInvoice.mock.calls[1]).toEqual(['<v/>', limits, true])

    // A reading given up stops the worker if it takes long, as other work does.
    renderer.readInvoice.mockImplementationOnce(
        () => Promise.withResolvers<string>().promise,
    )
    const controller = new AbortController()
    const given = reader.read('<b/>', limits, { signal: controller.signal })
    await Promise.resolve()
    controller.abort()
    await expect(given).rejects.toMatchObject({ code: 'ABORTED' })
    await workerStop(renderer)
    expect(renderer.interrupt).toHaveBeenCalledTimes(1)
    await expect(
        reader.read('<c/>', limits, { signal: AbortSignal.abort() }),
    ).rejects.toMatchObject({ code: 'ABORTED' })
    expect(renderer.readInvoice).toHaveBeenCalledTimes(3)
    pdf.close()
    await expect(reader.read('<a/>', limits)).rejects.toMatchObject({
        code: 'ENGINE_CLOSED',
    })
})

test('page content is immutable and shared across concurrent search and selection requests', async () => {
    const { pdf, renderer } = fixture(1024)
    const [a, b] = await Promise.all([
        pdf.getPageContent(0, { priority: 'background' }),
        pdf.getPageContent(0),
    ])
    expect(a).toBe(b)
    expect(Object.isFrozen(a.text[0])).toBe(true)
    await pdf.renderPage(0, { scale: 2 })
    expect(await pdf.getPageContent(0)).toBe(a)
    expect(renderer.content).toHaveBeenCalledTimes(1)
    await expect(pdf.getPageContent(-1)).rejects.toThrow(RangeError)
    await expect(
        pdf.getPageContent(0, { signal: AbortSignal.abort() }),
    ).rejects.toMatchObject({ code: 'ABORTED' })
    pdf.close()
    await expect(pdf.getPageContent(0)).rejects.toMatchObject({
        code: 'ENGINE_CLOSED',
    })
    await expect(pdf.getPdfBlob()).rejects.toMatchObject({
        code: 'ENGINE_CLOSED',
    })
})

test('a visible raster can preempt full-text search without exposing stale text', async () => {
    const { pdf, renderer } = fixture(1024)
    const stale =
        Promise.withResolvers<Awaited<ReturnType<typeof renderer.content>>>()
    renderer.content.mockImplementationOnce(() => stale.promise)
    const content = pdf.getPageContent(1, { priority: 'background' })
    await Promise.resolve()
    await pdf.renderPage(0)
    stale.resolve({ text: [], links: [], fields: [] })
    expect((await content).text[0]?.text).toBe('Invoice')
    expect(renderer.interrupt).toHaveBeenCalledTimes(1)
    expect(renderer.content).toHaveBeenCalledTimes(2)
    pdf.close()
})

test('a late reply from preempted bookmark extraction does not populate the cache', async () => {
    const { pdf, renderer } = fixture()
    const stale =
        Promise.withResolvers<Awaited<ReturnType<typeof renderer.outline>>>()
    renderer.outline.mockImplementationOnce(() => stale.promise)
    const background = pdf.getOutline({ priority: 'background' })
    await Promise.resolve()

    const pixels = Promise.withResolvers<PdfPageFrame>()
    renderer.render.mockImplementationOnce(() => pixels.promise)
    const visible = pdf.renderPage(0)
    await workerStop(renderer)
    stale.resolve([{ title: 'Stale', page: 0, children: [] }])
    await Promise.resolve()
    const current = pdf.getOutline()
    pixels.resolve(frame(1))

    const [outline] = await Promise.all([current, background, visible])
    expect(outline[0]?.title).toBe('Page one')
    expect(renderer.outline).toHaveBeenCalledTimes(2)
    pdf.close()
})

test('serializes bookmark and file operations and snapshots pending edits', async () => {
    const { pdf, renderer } = fixture()
    const edits = { contact: 'Sam' }
    const pages = [1, 0]
    const cover = new Uint8Array([1, 2])
    const terms = { pdf: new Blob(['terms']), pages: [2] }
    const pending = pdf.getPdfBlob({
        formValues: edits,
        pages,
        before: [cover],
        after: [terms],
    })
    edits.contact = 'Pat'
    pages.pop()
    cover.fill(0)
    terms.pages.pop()
    await pending
    const [{ values, parts }] = renderer.file.mock.calls[0]!
    expect(values).toEqual({ contact: 'Sam' })
    expect(parts).toMatchObject({
        pages: [1, 0],
        before: [{ pages: undefined }],
        after: [{ pdf: terms.pdf, pages: [2] }],
    })
    expect(await parts!.before![0]!.pdf.bytes()).toEqual(new Uint8Array([1, 2]))
    await pdf.getPdfBlob({ before: [], after: [] })
    expect(renderer.file).toHaveBeenLastCalledWith({})
    expect(pdf.isEncrypted).toBe(false)
    expect(await pdf.getOutline()).toEqual([
        { title: 'Page one', page: 0, children: [] },
    ])
    await expect(
        pdf.getOutline({ signal: AbortSignal.abort() }),
    ).rejects.toMatchObject({ code: 'ABORTED' })
    pdf.close()
    await expect(pdf.getOutline()).rejects.toMatchObject({
        code: 'ENGINE_CLOSED',
    })
})

test('coalesces concurrent identical renders, promotes priority, caches outline and isolates waiter aborts', async () => {
    const { pdf, renderer } = fixture(1024)
    const pending = Promise.withResolvers<PdfPageFrame>()
    renderer.render.mockImplementationOnce(() => pending.promise)
    const controller = new AbortController()
    const first = pdf.renderPage(0, {
        priority: 'background',
        signal: controller.signal,
    })
    const second = pdf.renderPage(0, { priority: 'visible' })
    controller.abort()
    await expect(first).rejects.toMatchObject({ code: 'ABORTED' })
    expect(renderer.interrupt).not.toHaveBeenCalled()
    pending.resolve(frame(7))
    const rendered = await second
    expect(rendered.rgba[0]).toBe(7)
    expect(renderer.render).toHaveBeenCalledTimes(1)

    const outlineA = await pdf.getOutline()
    const outlineB = await pdf.getOutline()
    expect(outlineA).toBe(outlineB)
    expect(Object.isFrozen(outlineA)).toBe(true)
    expect(Object.isFrozen(outlineA[0])).toBe(true)
    expect(renderer.outline).toHaveBeenCalledTimes(1)
    pdf.close()
})
