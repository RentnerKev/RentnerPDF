import { expect, mock, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import {
    createEngine,
    invoiceToXml,
    type DocumentInput,
    type PageSelection,
    type RentnerPdfError,
} from '@rentnerkev/pdf'
import {
    openPdf,
    type PdfAnnotation,
    type PdfFileOptions,
} from '@rentnerkev/pdf/viewer/core'
import {
    findMatches,
    searchTerm,
} from '../../react/Components/PdfViewer/viewer-search.ts'
import type {
    ViewerRequest,
    ViewerResponse,
} from '../../viewer/Types/protocol.types.ts'
import { corpusFonts } from '../corpus/theme.ts'
import { fixture } from '../fixtures.ts'
import { eInvoiceSamples } from '../standards/e-invoices.tsx'

async function openInWorker(fields: Record<string, unknown>) {
    const worker = new Worker(
        new URL('../../wasm/pkg/rentnerpdf_viewer.js', import.meta.url),
    )
    try {
        const reply = Promise.withResolvers<unknown>()
        worker.addEventListener('message', (event) => reply.resolve(event.data))
        worker.addEventListener('error', reply.reject)
        const pdf = new Blob([new Uint8Array(fixture('pdf/letterhead.pdf'))])
        worker.postMessage({ type: 'open', source: { pdf }, ...fields }, [])
        return await reply.promise
    } finally {
        worker.terminate()
    }
}

test('only the worker location determines which WASM file is loaded', async () => {
    await expect(
        openInWorker({ base: './unused/', module: new ArrayBuffer(0) }),
    ).resolves.toMatchObject({ type: 'opened' })
})

test('the worker rejects URLs and byte buffers as cached modules', async () => {
    const invalid = {
        type: 'failed',
        error: {
            name: 'TypeError',
            message: 'Invalid cached PDF viewer module',
        },
    }
    await expect(
        openInWorker({ cachedModule: './other.wasm' }),
    ).resolves.toMatchObject(invalid)
    await expect(
        openInWorker({ cachedModule: new ArrayBuffer(0) }),
    ).resolves.toMatchObject(invalid)
})

test('the bundled worker owns just the PDF view and reopens it after aborting a raster', async () => {
    const bytes = fixture('pdf/letterhead.pdf')
    const buffer = new Uint8Array(bytes.length + 20)
    buffer.set(bytes, 10)
    const opening = openPdf(buffer.subarray(10, -10), { cacheBytes: 0 })
    buffer.fill(0)
    const pdf = await opening
    try {
        expect(pdf.pageCount).toBe(1)
        const controller = new AbortController()
        const pending = pdf.renderPage(0, {
            scale: 3,
            signal: controller.signal,
        })
        await Promise.resolve()
        controller.abort()
        await expect(pending).rejects.toMatchObject({ code: 'ABORTED' })
        await expect(pdf.renderPage(0, { scale: 100 })).rejects.toMatchObject({
            code: 'LIMIT_EXCEEDED',
        })
        const frame = await pdf.renderPage(0)
        expect(frame.width).toBe(Math.ceil(pdf.getPageSize(0).width))
        expect(frame.rgba.some((value) => value !== 255)).toBe(true)
    } finally {
        pdf.close()
    }
})

test('cancelling during worker restart keeps the next worker free of stale requests', async () => {
    const first = new AbortController()
    const restarting = new AbortController()
    const renders: [number, number][] = []
    let workers = 0
    class TestWorker extends EventTarget {
        readonly id = ++workers

        postMessage(request: ViewerRequest) {
            const reply = (data: ViewerResponse) =>
                this.dispatchEvent(new MessageEvent('message', { data }))
            function open() {
                return reply({
                    type: 'opened',
                    encrypted: false,
                    sizes: new Float64Array([1, 1, 1, 1]),
                })
            }
            queueMicrotask(() => {
                if (request.type === 'open') {
                    if (this.id === 2) {
                        // The reply comes after the worker was stopped.
                        restarting.abort()
                        setTimeout(open, 40)
                    } else open()
                }
                if (request.type === 'render') {
                    renders.push([this.id, request.index])
                    // The first worker never answers.
                    if (this.id === 1) return
                    setTimeout(
                        () =>
                            reply({
                                type: 'rendered',
                                frame: {
                                    width: 1,
                                    height: 1,
                                    rgba: new Uint8ClampedArray([
                                        request.index,
                                        0,
                                        0,
                                        255,
                                    ]),
                                },
                            }),
                        0,
                    )
                }
            })
        }

        terminate() {}
    }

    const worker = globalThis.Worker
    globalThis.Worker = TestWorker as unknown as typeof Worker
    try {
        const pdf = await openPdf(new Blob(['PDF']), { cacheBytes: 0 })
        try {
            const active = pdf.renderPage(0, { signal: first.signal })
            await Promise.resolve()
            first.abort()
            await expect(active).rejects.toMatchObject({ code: 'ABORTED' })

            // Another scale, because the same one would take over the page
            // that the first worker still draws.
            const cancelled = pdf.renderPage(0, {
                scale: 2,
                signal: restarting.signal,
            })
            const current = pdf.renderPage(1)
            await expect(cancelled).rejects.toMatchObject({ code: 'ABORTED' })
            expect((await current).rgba[0]).toBe(1)
            await Bun.sleep(50)
            expect(renders).toEqual([
                [1, 0],
                [3, 1],
            ])
        } finally {
            pdf.close()
        }
    } finally {
        globalThis.Worker = worker
    }
})

test('neither opening the file nor the first page of a worker makes pages count as slow', async () => {
    const terminated: number[] = []
    let workers = 0
    let drawing = Promise.withResolvers<void>()
    /** What happens to the next page; all others arrive at once. */
    let next: 'slow' | 'fails' | undefined
    class TestWorker extends EventTarget {
        readonly id = ++workers

        #reply(data: ViewerResponse, delay: number) {
            setTimeout(
                () => this.dispatchEvent(new MessageEvent('message', { data })),
                delay,
            )
        }

        postMessage(request: ViewerRequest) {
            if (request.type === 'open')
                this.#reply(
                    {
                        type: 'opened',
                        encrypted: false,
                        sizes: new Float64Array([1, 1, 1, 1]),
                    },
                    this.id === 1 ? 0 : 40,
                )
            if (request.type !== 'render') return
            const outcome = next
            next = undefined
            drawing.resolve()
            if (outcome === 'fails') this.dispatchEvent(new Event('error'))
            else
                this.#reply(
                    {
                        type: 'rendered',
                        frame: {
                            width: 1,
                            height: 1,
                            rgba: new Uint8ClampedArray(4),
                        },
                    },
                    outcome === 'slow' ? 40 : 0,
                )
        }

        terminate() {
            terminated.push(this.id)
        }
    }

    const worker = globalThis.Worker
    globalThis.Worker = TestWorker as unknown as typeof Worker
    try {
        const pdf = await openPdf(new Blob(['PDF']), { cacheBytes: 0 })
        async function cancel() {
            const controller = new AbortController()
            drawing = Promise.withResolvers()
            const page = pdf.renderPage(0, { signal: controller.signal })
            await drawing.promise
            controller.abort()
            await expect(page).rejects.toMatchObject({ code: 'ABORTED' })
        }
        try {
            next = 'slow'
            await pdf.renderPage(1)
            await cancel()
            await pdf.renderPage(1)
            expect(terminated).toEqual([])

            // The worker has drawn before, so this page counts.
            next = 'slow'
            await pdf.renderPage(1)
            await cancel()
            expect(terminated).toEqual([1])

            // The second worker opens the file and draws two fast pages.
            await pdf.renderPage(1)
            await pdf.renderPage(1)
            await cancel()
            await pdf.renderPage(1)
            expect(terminated).toEqual([1])

            // A worker that fails is replaced without the document.
            next = 'fails'
            await expect(pdf.renderPage(1)).rejects.toThrow()
            expect(terminated).toEqual([1, 2])
            await pdf.renderPage(1)
            await cancel()
            await pdf.renderPage(1)
            expect(terminated).toEqual([1, 2])
        } finally {
            pdf.close()
        }
    } finally {
        globalThis.Worker = worker
    }
})

test('a page compiles the PDF engine while the worker loads and falls back to the worker', async () => {
    const requests: ViewerRequest[] = []
    class TestWorker extends EventTarget {
        postMessage(request: ViewerRequest) {
            requests.push(request)
            if (request.type === 'open')
                queueMicrotask(() =>
                    this.dispatchEvent(
                        new MessageEvent('message', {
                            data: {
                                type: 'opened',
                                encrypted: false,
                                sizes: new Float64Array([1, 1]),
                            } satisfies ViewerResponse,
                        }),
                    ),
                )
        }

        terminate() {}
    }
    // The smallest valid WebAssembly module: magic number and version.
    const module = new WebAssembly.Module(
        new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]),
    )
    const fetched: string[] = []
    let fails = false
    const compileStreaming = mock(() =>
        fails
            ? Promise.reject(new TypeError('Incorrect response MIME type'))
            : Promise.resolve(module),
    )
    const page = globalThis as { document?: unknown }
    const saved = {
        worker: globalThis.Worker,
        fetch: globalThis.fetch,
        compileStreaming: WebAssembly.compileStreaming,
    }
    globalThis.Worker = TestWorker as unknown as typeof Worker
    globalThis.fetch = (async (url: string | URL) => {
        fetched.push(String(url))
        return new Response(new Uint8Array([37, 80, 68, 70]))
    }) as typeof fetch
    WebAssembly.compileStreaming = compileStreaming
    page.document = {}
    async function open(assetBaseUrl: string) {
        requests.length = 0
        const pdf = await openPdf('https://example.test/invoice.pdf', {
            assetBaseUrl,
            rangeRequests: false,
        })
        pdf.close()
        return requests.map(({ type, ...rest }) =>
            type === 'open'
                ? {
                      type,
                      module: (rest as { cachedModule?: unknown }).cachedModule,
                  }
                : { type },
        )
    }
    try {
        const base = 'https://cdn.example.test/compiled/'
        expect(await open(base)).toEqual([{ type: 'open', module }])
        expect(fetched).toContain(`${base}wasm/pkg/rentnerpdf_viewer.wasm`)

        fails = true
        const failing = 'https://cdn.example.test/policy/'
        expect(await open(failing)).toEqual([
            { type: 'open', module: undefined },
        ])
        // The page does not try again; the worker compiles during download.
        expect(await open(failing)).toEqual([
            { type: 'prepare' },
            { type: 'open', module: undefined },
        ])
        expect(compileStreaming).toHaveBeenCalledTimes(2)
    } finally {
        globalThis.Worker = saved.worker
        globalThis.fetch = saved.fetch
        WebAssembly.compileStreaming = saved.compileStreaming
        delete page.document
    }
})

test('direct preview lays out text and SVG on mixed-size pages without opening a PDF', async () => {
    const pdf = await openPdf({
        document: {
            pages: [
                {
                    size: { width: 120, height: 54 },
                    children: [{ t: 'text', text: 'Invoice' }],
                },
                {
                    size: { width: 64, height: 48 },
                    children: [
                        {
                            t: 'svg',
                            src: '<svg width="20" height="20" xmlns="http://www.w3.org/2000/svg"><rect fill="#00ff00" width="20" height="20"/></svg>',
                        },
                    ],
                },
            ],
        },
    })
    try {
        expect(pdf.pageCount).toBe(2)
        expect(pdf.getPageSize(1)).toEqual({ width: 64, height: 48 })
        const [text, graphic] = await Promise.all([
            pdf.renderPage(0),
            pdf.renderPage(1, { scale: 2 }),
        ])
        expect(text.rgba.some((value) => value !== 255)).toBe(true)
        expect([graphic.width, graphic.height]).toEqual([128, 96])
        expect([...graphic.rgba.subarray(0, 4)]).toEqual([0, 255, 0, 255])
    } finally {
        pdf.close()
    }
})

test('the viewer returns the original PDF without another download and exports a direct layout on demand', async () => {
    const pdf = await openPdf({
        document: {
            pages: [{ children: [{ t: 'text', text: 'Invoice 357' }] }],
        },
    })
    try {
        const { text } = await pdf.getPageContent(0)
        expect(text.map((run) => run.text).join('')).toContain('Invoice')
        const blob = await pdf.getPdfBlob()
        expect(blob.type).toBe('application/pdf')
        const bytes = await blob.arrayBuffer()
        expect(new TextDecoder().decode(bytes.slice(0, 5))).toBe('%PDF-')
        const reopened = await openPdf(new Blob([bytes], { type: 'text/html' }))
        try {
            const copy = await reopened.getPdfBlob()
            expect(copy.type).toBe('application/pdf')
            expect(new Uint8Array(await copy.arrayBuffer())).toEqual(
                new Uint8Array(bytes),
            )
            const extracted = await reopened.getPageContent(0)
            expect(extracted.text.map((run) => run.text).join('')).toContain(
                'Invoice',
            )
            expect(extracted.text[0]?.width).toBeGreaterThan(0)
        } finally {
            reopened.close()
        }
    } finally {
        pdf.close()
    }
})

test('finds complete RTL words after rendering and reopening a PDF with positioned marks', async () => {
    const texts = ['فاتورة', 'مرحبا بالعالم', 'שָׁלוֹם', 'שלום עולם']
    const engine = await createEngine({ fonts: corpusFonts })
    try {
        const bytes = await engine.render({
            pages: texts.map((text) => ({
                children: [
                    {
                        t: 'text',
                        text,
                        lang: text.startsWith('ש') ? 'he' : 'ar',
                    },
                ],
            })),
        })
        const pdf = await openPdf(bytes)
        try {
            const pages = await Promise.all(
                texts.map((_, index) => pdf.getPageContent(index)),
            )
            for (const [index, page] of pages.entries()) {
                const term = searchTerm(texts[index]!)
                expect(findMatches(page.text, index, term, 10)).toHaveLength(1)
            }
        } finally {
            pdf.close()
        }
    } finally {
        await engine.close()
    }
})

test('preserves scaled geometry, bookmarks and relative links across a form revision', async () => {
    const pdf = await openPdf(fixture('pdf/viewer-form.pdf'))
    try {
        const missing = await pdf
            .getPdfBlob({ formValues: { notes: 'Łukasz 李' } })
            .catch((error: unknown) => error)
        expect(missing).toMatchObject({ code: 'INCOMPLETE_RENDER' })
        const filled = await pdf.getPdfBlob({ formValues: { notes: 'Dvořák' } })
        const reopened = await openPdf(filled)
        try {
            expect(reopened.getPageSize(0)).toEqual({ width: 480, height: 400 })
            expect(await reopened.getOutline()).toMatchObject([
                { title: 'Notes', page: 0, left: 40, top: 140 },
            ])
            const content = await reopened.getPageContent(0)
            expect(content.links).toMatchObject([
                {
                    href: 'https://example.test/guide/chapter.html',
                    x: 40,
                    y: 40,
                    width: 80,
                    height: 40,
                },
            ])
            expect(content.fields).toMatchObject([
                { name: 'notes', value: 'Dvořák', x: 40, y: 140 },
            ])
            expect(content.text.map((run) => run.text)).toContain('Dvořák')
        } finally {
            reopened.close()
        }
    } finally {
        pdf.close()
    }
})

test('shapes form text with the fonts of the application', async () => {
    const pdf = await openPdf(fixture('pdf/viewer-form.pdf'))
    // `expect().rejects` stops the event loop that the worker's files need.
    function failure(options: PdfFileOptions) {
        return pdf.getPdfBlob(options).then(
            () => undefined,
            (error: unknown) => error,
        )
    }
    try {
        for (const [notes, font] of [
            ['שלום עולם', 'fonts/web/NotoSansHebrew-Regular.woff2'],
            ['שלום', 'fonts/web/NotoSansHebrew-Regular.woff'],
            ['汉字', 'fonts/web/NotoSansSC-Subset.woff2'],
            ['مرحبا بالعالم', 'fonts/NotoNaskhArabic-Regular.ttf'],
            ['हिन्दी', 'fonts/NotoSansDevanagari-Subset.ttf'],
            ['漢字', 'fonts/NotoSansCJKjp-Subset.otf'],
        ] as const) {
            const formValues = { notes }
            // eslint-disable-next-line no-await-in-loop -- One document answers one request at a time.
            expect(await failure({ formValues })).toMatchObject({
                code: 'INCOMPLETE_RENDER',
                message: expect.stringContaining('formFonts'),
            })
            // eslint-disable-next-line no-await-in-loop -- As above.
            const filled = await pdf.getPdfBlob({
                formValues,
                formFonts: [fixture(font)],
            })
            // eslint-disable-next-line no-await-in-loop -- As above.
            const reopened = await openPdf(filled)
            try {
                // eslint-disable-next-line no-await-in-loop -- As above.
                const { fields, text } = await reopened.getPageContent(0)
                expect(fields).toMatchObject([{ name: 'notes', value: notes }])
                expect(text.map((run) => run.text)).toContain(notes)
            } finally {
                reopened.close()
            }
        }
        // Marks need no font of their own, and the document stays open.
        const filled = await pdf.getPdfBlob({
            formValues: { notes: 'Ze\u0301' },
        })
        expect(filled.size).toBeGreaterThan(0)
        expect(
            await failure({
                formValues: { notes: 'مرحبا' },
                formFonts: [Uint8Array.of(1, 2, 3)],
            }),
        ).toMatchObject({ code: 'UNSUPPORTED_FONT' })
        const packed = fixture('fonts/web/NotoSansHebrew-Regular.woff2')
        expect(
            await failure({
                formValues: { notes: 'שלום' },
                formFonts: [packed.subarray(0, 4000)],
            }),
        ).toMatchObject({ code: 'UNSUPPORTED_FONT' })
        expect(
            await failure({
                formFonts: ['font.ttf'],
            }),
        ).toMatchObject({
            message: expect.stringContaining('formFonts[0] must be the bytes'),
        })
    } finally {
        pdf.close()
    }
})

test('exports Unicode widget appearances with bundled and source fonts', async () => {
    const engine = await createEngine({
        backend: 'wasm',
        fonts: [fixture('fonts/NotoSansCJKjp-Subset.otf')],
    })
    try {
        const bytes = await engine.render({
            pages: [
                {
                    size: { width: 240, height: 200 },
                    children: [{ t: 'text', text: '漢字' }],
                },
            ],
            formFields: [
                {
                    type: 'text',
                    name: 'name',
                    label: 'Name',
                    page: 1,
                    rect: { x: 20, y: 110, width: 150, height: 24 },
                },
            ],
        })
        const pdf = await openPdf(bytes)
        try {
            const value = 'Łukasz 字'
            const filled = await pdf.getPdfBlob({ formValues: { name: value } })
            const reopened = await openPdf(filled)
            try {
                const content = await reopened.getPageContent(0)
                expect(content.fields[0]?.value).toBe(value)
                expect(content.text.map((run) => run.text).join('')).toContain(
                    value,
                )
            } finally {
                reopened.close()
            }
            await expect(
                pdf.getPdfBlob({ formValues: { name: '🦄' } }),
            ).rejects.toMatchObject({
                code: 'INCOMPLETE_RENDER',
                message: expect.stringContaining('required font embedded'),
            })
        } finally {
            pdf.close()
        }
    } finally {
        await engine.close()
    }
})

/** What a reopened export shows: the size and the text of every page. */
async function reopen(pdf: Blob) {
    const opened = await openPdf(pdf)
    try {
        return await Promise.all(
            Array.from({ length: opened.pageCount }, async (_, index) => {
                const { text, fields } = await opened.getPageContent(index)
                return {
                    ...opened.getPageSize(index),
                    text: text.map((run) => run.text).join(''),
                    fields: fields.map(({ name, value }) => [name, value]),
                }
            }),
        )
    } finally {
        opened.close()
    }
}

const mixedPages: DocumentInput = {
    pages: [
        {
            size: { width: 120, height: 60 },
            children: [{ t: 'text', text: 'First' }],
        },
        {
            size: { width: 140, height: 80 },
            children: [{ t: 'text', text: 'Second' }],
        },
        {
            size: { width: 160, height: 100 },
            children: [{ t: 'text', text: 'Third' }],
        },
    ],
}

test('exports selected pages of a layout and of a PDF in their new order', async () => {
    const pages = [{ pageIndex: 2, rotate: 90 as const }, 0]
    const expected = [
        { width: 100, height: 160, text: 'Third', fields: [] },
        { width: 120, height: 60, text: 'First', fields: [] },
    ]
    const layout = await openPdf({ document: mixedPages })
    try {
        expect(await reopen(await layout.getPdfBlob({ pages }))).toEqual(
            expected,
        )
        const pdf = await openPdf(await layout.getPdfBlob())
        try {
            const exported = await pdf.getPdfBlob({ pages })
            expect(exported.type).toBe('application/pdf')
            expect(await reopen(exported)).toEqual(expected)
            // The open document keeps all of its pages.
            expect((await pdf.getPageContent(1)).text[0]?.text).toBe('Second')
            expect(await reopen(await pdf.getPdfBlob())).toHaveLength(3)
        } finally {
            pdf.close()
        }
    } finally {
        layout.close()
    }
})

test('an export of selected pages keeps the values filled into a form', async () => {
    const pdf = await openPdf(fixture('pdf/viewer-form.pdf'))
    try {
        const exported = await pdf.getPdfBlob({
            formValues: { notes: 'Dvořák' },
            pages: [{ pageIndex: 0, rotate: 180 }],
        })
        const [page] = await reopen(exported)
        expect(page).toMatchObject({
            width: 480,
            height: 400,
            fields: [['notes', 'Dvořák']],
        })
        expect(page?.text).toContain('Dvořák')
    } finally {
        pdf.close()
    }
})

test('merges other PDFs around a layout and around a filled form', async () => {
    const form = fixture('pdf/viewer-form.pdf')
    const layout = await openPdf({ document: mixedPages })
    try {
        const merged = await reopen(
            await layout.getPdfBlob({
                pages: [1],
                before: [{ pdf: form, pages: [{ pageIndex: 0, rotate: 90 }] }],
                after: [new Blob([form])],
            }),
        )
        expect(merged.map(({ width, height }) => [width, height])).toEqual([
            [400, 480],
            [140, 80],
            [480, 400],
        ])
        expect(merged[1]?.text).toBe('Second')
        expect(
            merged.map(({ fields }) => fields.map(([name]) => name)),
        ).toEqual([['notes'], [], ['notes_2']])
    } finally {
        layout.close()
    }

    const pdf = await openPdf(form)
    try {
        const [filled, added] = await reopen(
            await pdf.getPdfBlob({
                formValues: { notes: 'Dvořák' },
                after: [form.slice().buffer],
            }),
        )
        expect(filled?.fields).toEqual([['notes', 'Dvořák']])
        expect(added?.fields).not.toEqual([['notes_2', 'Dvořák']])
        expect(added?.fields).toHaveLength(1)
    } finally {
        pdf.close()
    }
})

test('names the PDF that cannot be merged and stays usable', async () => {
    const pdf = await openPdf(fixture('pdf/viewer-form.pdf'))
    try {
        function refused(options: Parameters<typeof pdf.getPdfBlob>[0]) {
            return pdf.getPdfBlob(options).catch((reason: unknown) => reason)
        }
        expect(
            await refused({ after: [new Blob(['not a PDF'])] }),
        ).toMatchObject({ code: 'UNSUPPORTED_PDF', path: 'sources[1]' })
        const form = new Blob([fixture('pdf/viewer-form.pdf')])
        expect(
            await refused({ pages: [4], before: [form, form] }),
        ).toMatchObject({
            code: 'INVALID_PAGE_SELECTION',
            path: 'sources[2].pages[0]',
        })
        expect(
            await refused({ after: ['report.pdf' as never] }),
        ).toBeInstanceOf(TypeError)
        expect(await reopen(await pdf.getPdfBlob())).toHaveLength(1)
    } finally {
        pdf.close()
    }
})

/** The comments of every page and whether a point of it has the mark color. */
async function readAnnotations(
    pdf: Blob,
    points: readonly (readonly [page: number, x: number, y: number])[],
) {
    const opened = await openPdf(pdf)
    try {
        return {
            comments: await Promise.all(
                Array.from({ length: opened.pageCount }, async (_, index) => {
                    const { comments = [] } = await opened.getPageContent(index)
                    return comments.map(({ text }) => text)
                }),
            ),
            marked: await Promise.all(
                points.map(async ([page, x, y]) => {
                    const { rgba, width } = await opened.renderPage(page)
                    const start = (y * width + x) * 4
                    return (
                        rgba.subarray(start, start + 3).join() === '255,222,77'
                    )
                }),
            ),
        }
    } finally {
        opened.close()
    }
}

test('writes highlights and comments into a layout and into a PDF', async () => {
    const annotations: PdfAnnotation[] = [
        {
            type: 'highlight',
            pageIndex: 2,
            boxes: [{ x: 100, y: 50, width: 40, height: 20 }],
        },
        {
            type: 'comment',
            pageIndex: 2,
            x: 20,
            y: 60,
            text: 'Größe <b>prüfen</b>\n合計',
        },
        { type: 'comment', pageIndex: 0, x: 90, y: 5, text: 'Ready?' },
    ]
    const inside = [2, 120, 60] as const
    const expected = {
        comments: [['Ready?'], [], ['Größe <b>prüfen</b>\n合計']],
        marked: [true, false],
    }
    const points = [inside, [2, 120, 75] as const]
    const layout = await openPdf({ document: mixedPages })
    try {
        expect(
            await readAnnotations(
                await layout.getPdfBlob({ annotations }),
                points,
            ),
        ).toEqual(expected)
        const pdf = await openPdf(await layout.getPdfBlob())
        try {
            const annotated = await pdf.getPdfBlob({ annotations })
            expect(await readAnnotations(annotated, points)).toEqual(expected)
            // An annotated file takes more of them.
            const again = await openPdf(annotated)
            try {
                const twice = await again.getPdfBlob({
                    annotations: [
                        {
                            type: 'comment',
                            pageIndex: 2,
                            x: 0,
                            y: 0,
                            text: 'Done',
                        },
                    ],
                })
                expect(
                    (await readAnnotations(twice, [inside])).comments,
                ).toEqual([
                    ['Ready?'],
                    [],
                    ['Größe <b>prüfen</b>\n合計', 'Done'],
                ])
            } finally {
                again.close()
            }
            // The export of the turned page takes its annotations along.
            const exported = await pdf.getPdfBlob({
                annotations,
                pages: [{ pageIndex: 2, rotate: 90 }],
            })
            expect(await readAnnotations(exported, [[0, 39, 120]])).toEqual({
                comments: [['Größe <b>prüfen</b>\n合計']],
                marked: [true],
            })
            // The open document stays as it is.
            expect((await pdf.getPageContent(2)).comments).toBeUndefined()
        } finally {
            pdf.close()
        }
    } finally {
        layout.close()
    }
})

test('keeps the values of a form next to the annotations', async () => {
    const pdf = await openPdf(fixture('pdf/viewer-form.pdf'))
    try {
        const annotated = await pdf.getPdfBlob({
            formValues: { notes: 'Dvořák' },
            annotations: [
                { type: 'comment', pageIndex: 0, x: 5, y: 5, text: 'Signed' },
            ],
        })
        const [page] = await reopen(annotated)
        expect(page?.fields).toEqual([['notes', 'Dvořák']])
        expect((await readAnnotations(annotated, [])).comments).toEqual([
            ['Signed'],
        ])
    } finally {
        pdf.close()
    }
})

/** The name and the text of the invoice file in a document. */
async function readInvoice(...source: Parameters<typeof openPdf>) {
    const pdf = await openPdf(...source)
    try {
        const file = await pdf.getInvoiceFile()
        return file && [file.name, await file.xml.text()]
    } finally {
        pdf.close()
    }
}

test('finds the same invoice data in a layout and in its PDF', async () => {
    const [{ invoice, document }] = eInvoiceSamples() as [
        ReturnType<typeof eInvoiceSamples>[0],
    ]
    const expected = [
        'factur-x.xml',
        invoiceToXml(invoice, { format: 'factur-x' }),
    ]
    expect(await readInvoice({ document })).toEqual(expected)
    const layout = await openPdf({ document })
    try {
        expect(await readInvoice(await layout.getPdfBlob())).toEqual(expected)
    } finally {
        layout.close()
    }
    expect(await readInvoice({ document: mixedPages })).toBeUndefined()
})

test('finds the invoice data that another program embedded', async () => {
    const xml = fixture('zugferd/factur-x.xml')
    const letter = fixture('pdf/letterhead.pdf')
    expect(await readInvoice(letter)).toBeUndefined()
    const pdf = await PDF.load(letter)
    pdf.addAttachment('terms.xml', new TextEncoder().encode('<terms/>'))
    pdf.addAttachment('ZUGFeRD-invoice.xml', xml)
    const expected = ['ZUGFeRD-invoice.xml', new TextDecoder().decode(xml)]
    expect(await readInvoice(await pdf.save())).toEqual(expected)
    pdf.setProtection({ userPassword: 'geheim' })
    expect(await readInvoice(await pdf.save(), { password: 'geheim' })).toEqual(
        expected,
    )
})

test('opens a file with its password however it is typed', async () => {
    await using engine = await createEngine()
    const encryption = { userPassword: 'gr\u00fcn' }
    const own = await engine.render(mixedPages, { encryption })
    // Another program hashes the password as it was typed.
    const other = await PDF.load(await engine.render(mixedPages))
    other.setProtection({ userPassword: 'gru\u0308n' })
    const typed = await other.save()
    for (const [file, password] of [
        [own, 'gr\u00fcn'],
        [own, 'gru\u0308n'],
        [typed, 'gru\u0308n'],
    ] as const) {
        // eslint-disable-next-line no-await-in-loop -- one viewer at a time
        const pdf = await openPdf(file, { password })
        expect(pdf.pageCount).toBe(mixedPages.pages.length)
        pdf.close()
    }
    await expect(openPdf(own, { password: 'green' })).rejects.toThrow(
        'Incorrect PDF password',
    )
})

test('refuses annotations without a place on a page', async () => {
    const pdf = await openPdf({ document: mixedPages })
    try {
        function refused(annotation: PdfAnnotation) {
            return pdf
                .getPdfBlob({ annotations: [annotation] })
                .catch((reason: unknown) => reason)
        }
        const comment = {
            type: 'comment',
            pageIndex: 0,
            x: 0,
            y: 0,
            text: '',
        } as const
        expect(await refused({ ...comment, pageIndex: 3 })).toBeInstanceOf(
            RangeError,
        )
        expect(await refused({ ...comment, x: Number.NaN })).toMatchObject({
            name: 'TypeError',
            message: 'annotations[0] must have finite coordinates',
        })
        const highlight = { type: 'highlight', pageIndex: 0 } as const
        const size = { message: 'annotations[0] must have boxes with a size' }
        expect(await refused({ ...highlight, boxes: [] })).toMatchObject(size)
        const flat = [{ x: 0, y: 0, width: 0, height: 9 }]
        expect(await refused({ ...highlight, boxes: flat })).toMatchObject(size)
    } finally {
        pdf.close()
    }
})

test('refuses pages the document does not have and stays usable', async () => {
    const pdf = await openPdf({ document: mixedPages })
    try {
        async function refused(pages: readonly PageSelection[]) {
            const error: unknown = await pdf
                .getPdfBlob({ pages })
                .catch((reason: unknown) => reason)
            expect(error).toMatchObject({ code: 'INVALID_PAGE_SELECTION' })
            return (error as RentnerPdfError).path
        }
        expect(await refused([0, 3])).toBe('pages[1]')
        expect(await refused([-1])).toBe('pages[0]')
        expect(await refused([])).toBe('pages')
        expect(await reopen(await pdf.getPdfBlob({ pages: [1] }))).toHaveLength(
            1,
        )
    } finally {
        pdf.close()
    }
})
