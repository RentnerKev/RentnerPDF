// The page's side of the viewer: what it makes of the replies of a worker,
// and files that arrive in parts.
import { describe, expect, mock, test } from 'bun:test'
import { PDF } from '@libpdf/core'
import { RentnerPdfError } from '../../engine/errors.ts'
import { renderXmlInvoice } from '../../invoice/render-xml-invoice.ts'
import { expectPdf, openViewerSource } from '../../viewer/client.ts'
import { openPdf, PdfPasswordError } from '../../viewer/core.ts'
import {
    invoiceReader,
    xmlInvoiceDocument,
} from '../../viewer/internal-document.ts'
import type {
    InternalViewerDocument,
    ViewerXmlFile,
} from '../../viewer/Types/document.types.ts'
import {
    readDocumentInvoice,
    validateDocumentInvoice,
} from '../../viewer/read-invoice.ts'
import type {
    ViewerLayoutInput,
    ViewerRequest,
    ViewerResponse,
} from '../../viewer/Types/protocol.types.ts'
import type {
    OpenPdfOptions,
    PdfOpenError,
    PdfSource,
    PdfViewerDocument,
} from '../../viewer/Types/viewer.types.ts'
import { xmlInvoiceLayout } from '../../viewer/xml-invoice-layout.ts'
import { fixture } from '../fixtures.ts'
import { block, filler, pdfOf, serve } from './range-server.ts'

type Reply = ViewerResponse | Event | Error | undefined | object

/** Opens files in workers that answer every request with `answer`. */
async function withWorkers(
    answer: (request: ViewerRequest, worker: number) => Reply,
    run: (terminated: readonly number[]) => Promise<void>,
): Promise<void> {
    const terminated: number[] = []
    let workers = 0
    class ScriptedWorker extends EventTarget {
        readonly id = ++workers
        postMessage(request: ViewerRequest) {
            if (request.type === 'prepare') return
            const reply = answer(request, this.id)
            if (reply instanceof Error) throw reply
            queueMicrotask(() =>
                this.dispatchEvent(
                    reply instanceof Event
                        ? reply
                        : new MessageEvent('message', { data: reply }),
                ),
            )
        }
        terminate() {
            terminated.push(this.id)
        }
    }
    const { Worker } = globalThis
    globalThis.Worker = ScriptedWorker as unknown as typeof Worker
    try {
        await run(terminated)
    } finally {
        globalThis.Worker = Worker
    }
}

/**
 * Serves a copy of the invoice reader that no page compiles, as under a
 * policy without 'wasm-unsafe-eval', and counts its downloads.
 */
async function withRefusedReader(
    run: (assetBaseUrl: string, downloads: () => number) => Promise<void>,
): Promise<void> {
    let downloads = 0
    const server = Bun.serve({
        port: 0,
        fetch() {
            downloads++
            return new Response('not WebAssembly', {
                headers: { 'content-type': 'application/wasm' },
            })
        },
    })
    try {
        await run(server.url.href, () => downloads)
    } finally {
        await server.stop(true)
    }
}

function opened(sizes: unknown = new Float64Array([100, 200])) {
    return {
        type: 'opened',
        encrypted: false,
        sizes,
    }
}
function content(fields: readonly object[]) {
    return {
        type: 'content',
        content: { text: [], links: [], fields },
    }
}
const file = new Blob(['PDF'])

async function locked(
    protection: Parameters<PDF['setProtection']>[0] = {
        userPassword: 'geheim',
    },
) {
    const pdf = await PDF.load(fixture('pdf/viewer-form.pdf'))
    pdf.setProtection(protection)
    return pdf.save()
}

function randomBytes(length: number) {
    const bytes = new Uint8Array(length)
    for (let at = 0; at < length; at += 65_536)
        crypto.getRandomValues(bytes.subarray(at, at + 65_536))
    return bytes
}

/** A file with much more data than its page and its invoice need. */
async function large() {
    const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
    pdf.addAttachment('factur-x.xml', fixture('zugferd/factur-x.xml'))
    pdf.addAttachment('data.bin', randomBytes(3_000_000))
    return pdf.save()
}

describe('replies of the viewer worker', () => {
    test('a document needs valid page sizes', async () => {
        for (const sizes of [
            [100, 200],
            new Float64Array(),
            new Float64Array([100]),
            new Float64Array([100, 0]),
            new Float64Array([NaN, 100]),
        ])
            // eslint-disable-next-line no-await-in-loop -- One worker after another.
            await withWorkers(
                () => opened(sizes),
                async (terminated) => {
                    await expect(openPdf(file)).rejects.toThrow(
                        'Invalid PDF viewer page dimensions',
                    )
                    expect(terminated).toEqual([1])
                },
            )
    })

    test('an answer to another question is an error', async () => {
        await withWorkers(
            () => ({ type: 'outline', items: [] }),
            async () => {
                await expect(openPdf(file)).rejects.toThrow(
                    'Expected PDF viewer to open',
                )
            },
        )
        await withWorkers(
            () => opened(),
            async () => {
                const pdf = await openPdf(file)
                await expect(pdf.renderPage(0)).rejects.toThrow(
                    'Expected PDF viewer pixels',
                )
                await expect(pdf.getPageContent(0)).rejects.toThrow(
                    'Expected PDF page content',
                )
                await expect(pdf.getOutline()).rejects.toThrow(
                    'Expected PDF bookmarks',
                )
                await expect(pdf.getInvoiceFile()).rejects.toThrow(
                    'Expected invoice data',
                )
                await expect(
                    pdf.getPdfBlob({ formValues: { name: 'x' } }),
                ).rejects.toThrow('Expected a PDF file')
                pdf.close()
            },
        )
        await withWorkers(
            () => ({}),
            async () => {
                await expect(openPdf(file)).rejects.toThrow(
                    'Invalid PDF viewer reply',
                )
            },
        )
    })

    test('a worker that cannot load or answer fails its file', async () => {
        const failures: [Reply, string][] = [
            [new ErrorEvent('error', { message: 'blocked' }), 'blocked'],
            [new ErrorEvent('error'), 'PDF viewer worker failed to load'],
            [new MessageEvent('messageerror'), 'Cannot read PDF viewer reply'],
            [new Error('cannot be cloned'), 'cannot be cloned'],
        ]
        for (const [reply, message] of failures)
            // eslint-disable-next-line no-await-in-loop -- One worker after another.
            await withWorkers(
                () => reply,
                async (terminated) => {
                    await expect(openPdf(file)).rejects.toThrow(message)
                    expect(terminated).toEqual([1])
                },
            )
    })

    test('a page that stops the engine gets a new worker for the next', async () => {
        await withWorkers(
            (request, worker) => {
                if (request.type === 'open') return opened()
                return worker === 1
                    ? {
                          type: 'failed',
                          error: { name: 'RuntimeError', message: 'stopped' },
                      }
                    : { type: 'outline', items: [] }
            },
            async (terminated) => {
                const pdf = await openPdf(file)
                await expect(pdf.getOutline()).rejects.toThrow('stopped')
                expect(terminated).toEqual([1])
                expect(await pdf.getOutline()).toEqual([])
                pdf.close()
                expect(terminated).toEqual([1, 2])
            },
        )
    })

    test('a file never changes its pages while it is open', async () => {
        await withWorkers(
            (request, worker) => {
                if (request.type !== 'open')
                    return {
                        type: 'failed',
                        error: { name: 'RuntimeError', message: 'stopped' },
                    }
                return opened(new Float64Array([100, 200 + worker]))
            },
            async () => {
                const pdf = await openPdf(file)
                await expect(pdf.getOutline()).rejects.toThrow('stopped')
                await expect(pdf.getOutline()).rejects.toThrow(
                    'PDF page dimensions changed while loading',
                )
                pdf.close()
            },
        )
    })
})

describe('the engine a worker compiled', () => {
    const engine = { compiled: 'PDF engine' }

    /** The engine each file is opened with and whether the page asks for it. */
    async function openTwice(
        open: typeof openPdf,
    ): Promise<[object | undefined, boolean | undefined][]> {
        const asked: [object | undefined, boolean | undefined][] = []
        // A base of its own keeps the engine of these workers from others.
        const assetBaseUrl = `https://engine.test/${crypto.randomUUID()}/`
        await withWorkers(
            (request) => {
                if (request.type !== 'open') return undefined
                asked.push([request.cachedModule, request.returnModule])
                return {
                    ...opened(),
                    cachedModule: request.returnModule ? engine : undefined,
                }
            },
            async () => {
                const first = await open(file, { assetBaseUrl })
                first.close()
                const next = await open(file, { assetBaseUrl })
                next.close()
            },
        )
        return asked
    }

    test('stays with a page that may compile WebAssembly for its next file', async () => {
        expect(await openTwice(openPdf)).toEqual([
            [undefined, true],
            [engine, true],
        ])
    })

    test('stays in the workers where the page may not compile WebAssembly', async () => {
        // As under a policy without 'wasm-unsafe-eval', which Firefox also
        // applies to modules that a worker passes to the page (#392).
        const { Module } = WebAssembly
        let probes = 0
        Reflect.set(WebAssembly, 'Module', function refuse() {
            probes++
            throw new WebAssembly.CompileError('blocked by CSP')
        })
        try {
            // A client of its own, which has not asked the page yet.
            for (const module of ['startup', 'client-worker'])
                delete require.cache[
                    require.resolve(`../../viewer/${module}.ts`)
                ]
            const fresh = `../../viewer/client.ts?${crypto.randomUUID()}`
            const client = (await import(
                fresh
            )) as typeof import('../../viewer/client.ts')
            expect(await openTwice(client.openPdf)).toEqual([
                [undefined, false],
                [undefined, false],
            ])
            expect(probes).toBe(1)
        } finally {
            WebAssembly.Module = Module
        }
    })
})

describe('the module that saves changes', () => {
    const field = { name: 'note', type: 'text', value: '' }
    const saved = { type: 'exported', pdf: file }

    /** What a page that can compile a stream loads and passes on. */
    async function saveForm(
        fields: readonly object[],
        encrypted = false,
    ): Promise<{ loaded: string[]; writer: unknown }> {
        const loaded: string[] = []
        let writer: unknown
        const page = globalThis as { document?: unknown }
        const { fetch } = globalThis
        const { compileStreaming } = WebAssembly
        page.document = {}
        globalThis.fetch = ((url: URL) => {
            loaded.push(url.pathname.split('/').at(-1)!)
            return Promise.resolve(url)
        }) as unknown as typeof fetch
        WebAssembly.compileStreaming = (async (source: Promise<URL>) => ({
            compiled: (await source).pathname.split('/').at(-1),
        })) as unknown as typeof compileStreaming
        try {
            await withWorkers(
                (request) => {
                    if (request.type === 'open')
                        return { ...opened(), encrypted }
                    if (request.type === 'content') return content(fields)
                    if (request.type === 'fill') ({ writer } = request)
                    return saved
                },
                async () => {
                    // A base of its own has no modules of another test.
                    const assetBaseUrl = `https://save.test/${crypto.randomUUID()}/`
                    const pdf = await openPdf(file, { assetBaseUrl })
                    await pdf.getPageContent(0)
                    await Bun.sleep(0)
                    if (!encrypted)
                        await pdf.getPdfBlob({ formValues: { note: 'x' } })
                    pdf.close()
                },
            )
        } finally {
            delete page.document
            globalThis.fetch = fetch
            WebAssembly.compileStreaming = compileStreaming
        }
        return { loaded, writer }
    }

    test('is there before somebody saves the form on a page', async () => {
        const name = 'rentnerpdf_viewer_writer.wasm'
        expect(await saveForm([field])).toEqual({
            loaded: [name],
            writer: { compiled: name },
        })
    })

    test('does not load for a file without changes to save', async () => {
        const readOnly = { ...field, readOnly: true }
        expect((await saveForm([])).loaded).toEqual([])
        expect((await saveForm([readOnly])).loaded).toEqual([])
        expect((await saveForm([field], true)).loaded).toEqual([])
    })
})

/** The engines that the page requests, and what has become of them. */
async function onPage(
    task: (engines: { base: string; signal: AbortSignal }[]) => unknown,
): Promise<void> {
    const page = globalThis as { document?: unknown }
    const { fetch } = globalThis
    const { compileStreaming } = WebAssembly
    const engines: { base: string; signal: AbortSignal }[] = []
    page.document = { baseURI: 'https://app.test/' }
    globalThis.fetch = ((url: URL | string, init: RequestInit) => {
        // What waits for a viewer is up to the tests of `preload.ts`.
        if (String(url).startsWith('https://app.test/'))
            return Promise.resolve(new Response(undefined, { status: 404 }))
        if (!String(url).endsWith('rentnerpdf_viewer.wasm'))
            return fetch(url, init)
        engines.push({
            base: new URL('../../', url).href,
            signal: init.signal!,
        })
        return new Promise((_, reject) => {
            init.signal!.addEventListener('abort', () =>
                reject(new Error('stopped')),
            )
        })
    }) as unknown as typeof fetch
    WebAssembly.compileStreaming = (async (source: Promise<never>) =>
        source) as unknown as typeof compileStreaming
    try {
        await withWorkers(
            () => opened(),
            async () => {
                await task(engines)
            },
        )
    } finally {
        delete page.document
        globalThis.fetch = fetch
        WebAssembly.compileStreaming = compileStreaming
    }
}
function newBase() {
    return `https://engine.test/${crypto.randomUUID()}/`
}

describe('the engine for a source of PdfViewer', () => {
    test('loads at once and only once, unless the path names XML', async () => {
        const base = newBase()
        await onPage((engines) => {
            expectPdf(undefined, base)
            expectPdf(file, base)
            expectPdf('/invoice.XML?copy=1', base)
            expectPdf('https://[', base)
            expectPdf('/api/invoices/7', 'https://[')
            expect(engines).toEqual([])
            expectPdf('/api/invoices/7', base)
            expectPdf(new URL('https://app.test/invoice.pdf'), base)
            expect(engines.map((engine) => engine.base)).toEqual([base])
        })
        // Not on a server.
        expect(() => expectPdf('/invoice.pdf', newBase())).not.toThrow()
    })

    test('stops when the file is XML, and starts again for a PDF', async () => {
        const base = newBase()
        const xml = URL.createObjectURL(new Blob(['<Invoice xmlns="urn:x"/>']))
        await onPage(async (engines) => {
            expectPdf(xml, base)
            const result = await openViewerSource(xml, { assetBaseUrl: base })
            expect('xml' in result).toBe(true)
            expect(engines.map(({ signal }) => signal.aborted)).toEqual([true])
            // The page can still compile the engine.
            expectPdf('/invoice.pdf', base)
            expect(engines.map(({ signal }) => signal.aborted)).toEqual([
                true,
                false,
            ])
        })
    })

    test('goes on for XML while another document needs it', async () => {
        const base = newBase()
        const xml = URL.createObjectURL(new Blob(['<Invoice xmlns="urn:x"/>']))
        await onPage(async (engines) => {
            expectPdf(xml, base)
            const controller = new AbortController()
            const pdf = openPdf(URL.createObjectURL(file), {
                assetBaseUrl: base,
                signal: controller.signal,
            })
            await openViewerSource(xml, { assetBaseUrl: base })
            expect(engines.map(({ signal }) => signal.aborted)).toEqual([false])
            controller.abort()
            await expect(pdf).rejects.toThrow()
        })
    })
})

describe('a locked file', () => {
    test('says whether a password was missing or wrong', async () => {
        const source = await locked()
        const missing = await openPdf(source).catch((error: unknown) => error)
        expect(missing).toBeInstanceOf(PdfPasswordError)
        expect(missing).toMatchObject({
            code: 'PASSWORD_REQUIRED',
            incorrect: false,
        })
        await expect(
            openPdf(source, { password: 'falsch' }),
        ).rejects.toMatchObject({
            code: 'INCORRECT_PASSWORD',
        })
    })

    test('asks until the caller gives up or knows the password', async () => {
        const source = await locked()
        const asked: boolean[] = []
        await expect(
            openPdf(source, {
                onPassword: (incorrect) => {
                    asked.push(incorrect)
                    if (asked.length > 2) throw new Error('given up')
                    return 'falsch'
                },
            }),
        ).rejects.toThrow('given up')
        expect(asked).toEqual([false, true, true])

        const pdf = await openPdf(source, { onPassword: () => 'geheim' })
        expect(pdf.isEncrypted).toBe(true)
        // The original file can be saved, but its form cannot be filled in.
        expect((await pdf.getPdfBlob()).size).toBe(source.length)
        await expect(
            pdf.getPdfBlob({ formValues: { notes: 'x' } }),
        ).rejects.toThrow('Cannot modify encrypted PDF forms')
        pdf.close()
    })

    test('ends after 100 wrong passwords', async () => {
        const source = await locked()
        let asked = 0
        function onPassword() {
            asked++
            return 'falsch'
        }
        await expect(openPdf(source, { onPassword })).rejects.toMatchObject({
            code: 'INCORRECT_PASSWORD',
        })
        expect(asked).toBe(100)
    })

    test('null from onPassword gives up', async () => {
        const source = await locked()
        for (const onPassword of [() => null, () => Promise.resolve(null)]) {
            // eslint-disable-next-line no-await-in-loop -- one file after the other
            await expect(openPdf(source, { onPassword })).rejects.toMatchObject(
                { code: 'PASSWORD_REQUIRED' },
            )
        }
    })

    test('opens without a password if only its owner has one', async () => {
        const source = await locked({ ownerPassword: 'chefin' })
        const pdf = await openPdf(source, {
            onPassword() {
                throw new Error('asked for a password')
            },
        })
        expect(pdf.isEncrypted).toBe(true)
        const { fields } = await pdf.getPageContent(0)
        expect(fields.length).toBeGreaterThan(0)
        expect(fields.every(({ readOnly }) => readOnly)).toBe(true)
        // It stays an encrypted file, which nobody changes.
        expect((await pdf.getPdfBlob()).size).toBe(source.length)
        await expect(
            pdf.getPdfBlob({ formValues: { notes: 'x' } }),
        ).rejects.toThrow('Cannot modify encrypted PDF forms')
        await expect(
            pdf.getPdfBlob({
                annotations: [
                    { type: 'comment', pageIndex: 0, x: 9, y: 9, text: 'x' },
                ],
            }),
        ).rejects.toThrow('Cannot annotate encrypted PDFs')
        await expect(pdf.getPdfBlob({ pages: [0] })).rejects.toMatchObject({
            code: 'UNSUPPORTED_PDF',
        })

        // Giving up a page stops its worker. The next one opens the file.
        const controller = new AbortController()
        const page = pdf.renderPage(0, { signal: controller.signal })
        controller.abort()
        await expect(page).rejects.toMatchObject({ code: 'ABORTED' })
        expect((await pdf.renderPage(0)).width).toBeGreaterThan(0)
        pdf.close()

        await expect(
            openPdf(source, { password: 'falsch' }),
        ).rejects.toMatchObject({ code: 'INCORRECT_PASSWORD' })
    })

    test('opens in the next worker without another request', async () => {
        const security = {}
        const rendered = {
            type: 'rendered',
            frame: { width: 1, height: 1, rgba: new Uint8ClampedArray(4) },
        }
        const opens: Extract<ViewerRequest, { type: 'open' }>[] = []
        await withWorkers(
            (request, worker) => {
                if (request.type !== 'open')
                    return worker === 1 ? new Event('error') : rendered
                opens.push(request)
                if (request.password === undefined) return { type: 'locked' }
                return {
                    ...opened(),
                    encrypted: true,
                    security: request.security ? undefined : security,
                }
            },
            async () => {
                const pdf = await openPdf(file, {
                    assetBaseUrl: newBase(),
                    onPassword: () => 'geheim',
                })
                await expect(pdf.renderPage(0)).rejects.toThrow()
                await pdf.renderPage(0)
                pdf.close()
            },
        )
        expect(opens.map((open) => [open.isEncrypted, open.security])).toEqual([
            [false, undefined],
            [true, undefined],
            [true, security],
        ])
    })
})

/** What `openPdf()` returns and the errors that it reports. */
async function openReporting(
    source: PdfSource,
    options: OpenPdfOptions = {},
): Promise<[pdf: PdfViewerDocument | undefined, errors: PdfOpenError[]]> {
    const errors: PdfOpenError[] = []
    const pdf = await openPdf(source, {
        ...options,
        onError: (error) => errors.push(error),
    })
    return [pdf, errors]
}

function giveUp(): never {
    throw new Error('given up')
}

describe('openPdf() with onError', () => {
    test('reports a missing and a wrong password', async () => {
        const source = await locked()
        const [missing, wrong, repeated] = await Promise.all([
            openReporting(source),
            openReporting(source, { password: 'falsch' }),
            openReporting(source, { onPassword: () => 'falsch' }),
        ])
        for (const [[pdf, errors], code] of [
            [missing, 'PASSWORD_REQUIRED'],
            [wrong, 'INCORRECT_PASSWORD'],
            [repeated, 'INCORRECT_PASSWORD'],
        ] as const) {
            expect(pdf).toBeUndefined()
            expect(errors).toHaveLength(1)
            expect(errors[0]).toBeInstanceOf(PdfPasswordError)
            expect(errors[0]?.code).toBe(code)
        }
    })

    test('reports what is no PDF, with a code', async () => {
        const text = new TextEncoder().encode('no PDF')
        const [broken, empty, address, cache] = await Promise.all([
            openReporting(text),
            openReporting(new Uint8Array()),
            openReporting('ftp://files.example.test/a.pdf'),
            openReporting(text, { cacheBytes: -1 }),
        ])
        for (const [pdf, errors] of [broken, empty, address, cache]) {
            expect(pdf).toBeUndefined()
            expect(errors).toHaveLength(1)
            expect(errors[0]).toBeInstanceOf(RentnerPdfError)
        }
        expect(broken[1][0]?.code).toBe('INVALID_DOCUMENT')
        expect(cache[1][0]).toMatchObject({
            code: 'INTERNAL',
            message: 'cacheBytes must be a non-negative safe integer',
            cause: expect.any(RangeError),
        })
    })

    test('opens like without it', async () => {
        const [pdf, errors] = await openReporting(await locked(), {
            onPassword: (incorrect) => (incorrect ? 'geheim' : 'falsch'),
        })
        expect(pdf?.pageCount).toBe(1)
        expect(errors).toEqual([])
        pdf?.close()
    })

    test('says nothing when the caller stops it', async () => {
        const source = await locked()
        const controller = new AbortController()
        const before = openReporting(source, { signal: AbortSignal.abort() })
        const during = openReporting(source, {
            signal: controller.signal,
            onPassword() {
                controller.abort()
                return new Promise<string>(() => {})
            },
        })
        const canceled = openReporting(source, { onPassword: () => null })
        expect(await Promise.all([before, during, canceled])).toEqual([
            [undefined, []],
            [undefined, []],
            [undefined, []],
        ])
    })

    test('errors of the own functions stay errors', async () => {
        const source = await locked()
        await expect(
            openReporting(source, { onPassword: giveUp }),
        ).rejects.toThrow('given up')
        await expect(
            openPdf(source, {
                onError() {
                    throw new Error('no message')
                },
            }),
        ).rejects.toThrow('no message')
    })
})

describe('how a file asks to be opened', () => {
    const report = pdfOf([
        [1, '<< /Type /Catalog /Pages 2 0 R /OpenAction [3 0 R /Fit] >>'],
        [2, '<< /Type /Pages /Kids [3 0 R] >>'],
        [3, '<< /Type /Page /Parent 2 0 R >>'],
        ...[4, 5, 6, 7, 8, 9].map((id) => [id, filler(3 * block)] as const),
    ])

    test.each([
        ['an object that is not in the file', 99, 2, [false, true]],
        [
            'one object after the other',
            0,
            5,
            [false, false, false, false, true],
        ],
    ])('does not wait for %s', async (_name, id, count, expected) => {
        const rounds = serve(report)
        const views: (boolean | undefined)[] = []
        try {
            await withWorkers(
                (request) => {
                    if (request.type !== 'open') return content([])
                    views.push(request.skipsView)
                    return request.skipsView
                        ? opened()
                        : {
                              type: 'missing',
                              id: id || views.length + 4,
                              isOptional: true,
                          }
                },
                async () => {
                    const pdf = await openPdf(
                        'https://files.example.test/report.pdf',
                        { assetBaseUrl: newBase() },
                    )
                    expect(pdf.initialView).toBeUndefined()
                    pdf.close()
                },
            )
        } finally {
            mock.restore()
        }
        expect(views).toEqual(expected)
        // The first two requests are for both ends of the file.
        expect(rounds).toHaveLength(count)
        expect(rounds.flat()).toHaveLength(count)
    })

    test('opens in the same worker if the connection fails', async () => {
        const views: (boolean | undefined)[] = []
        const workers: number[] = []
        // The object of the view is in none of the first two parts.
        serve(report, (start) => start > 0 && start < 8 * block)
        try {
            await withWorkers(
                (request, worker) => {
                    if (request.type !== 'open') return content([])
                    views.push(request.skipsView)
                    workers.push(worker)
                    return request.skipsView
                        ? opened()
                        : { type: 'missing', id: 6, isOptional: true }
                },
                async (terminated) => {
                    const pdf = await openPdf(
                        'https://files.example.test/report.pdf',
                        { assetBaseUrl: newBase() },
                    )
                    expect(pdf.initialView).toBeUndefined()
                    expect(terminated).toEqual([])
                    await pdf.getPageContent(0)
                    pdf.close()
                },
            )
        } finally {
            mock.restore()
        }
        expect(views).toEqual([false, true])
        expect(new Set(workers).size).toBe(1)
    })
})

describe('invoice data', () => {
    const xml = new Uint8Array(fixture('zugferd/factur-x.xml'))
    const unsupported = { status: 'unsupported' } as const
    const readInWorker = {
        type: 'invoiceReading',
        json: JSON.stringify(unsupported),
    }

    test('the page reads the XML where it can instantiate the reader', async () => {
        await withWorkers(
            (request) => (request.type === 'open' ? opened() : readInWorker),
            async () => {
                const pdf = await openPdf(file)
                const reading = await readDocumentInvoice(
                    pdf,
                    xml,
                    new AbortController().signal,
                )
                expect(reading).toMatchObject({
                    status: 'ready',
                    invoice: { number: { value: 'RE-2026-0042' } },
                })
                pdf.close()
            },
        )
    })

    test('the page validates the XML with the same copy of the reader', async () => {
        const asked: ViewerRequest[] = []
        await withWorkers(
            (request) => {
                if (request.type === 'open') return opened()
                asked.push(request)
                return readInWorker
            },
            async () => {
                const pdf = await openPdf(file)
                const validation = await validateDocumentInvoice(
                    pdf,
                    xml,
                    new AbortController().signal,
                )
                expect(validation).toMatchObject({
                    status: 'valid',
                    profile: 'EN 16931',
                    findings: [],
                })
                expect(asked).toEqual([])
                pdf.close()
            },
        )
    })

    test('the worker validates the XML that the page cannot', async () => {
        const asked: ViewerRequest[] = []
        const reading: ViewerRequest = {
            type: 'readInvoice',
            xml,
            limits: {
                maxInputBytes: 32 * 1024 * 1024,
                maxDepth: 64,
                maxElements: 1_000_000,
                maxAttributes: 1_000_000,
            },
        }
        await withRefusedReader(async (assetBaseUrl, downloads) =>
            withWorkers(
                (request) => {
                    if (request.type === 'open') return opened()
                    asked.push(request)
                    return readInWorker
                },
                async () => {
                    const pdf = await openPdf(file, { assetBaseUrl })
                    const { signal } = new AbortController()
                    expect(
                        await validateDocumentInvoice(pdf, xml, signal),
                    ).toEqual(unsupported)
                    expect(asked).toEqual([{ ...reading, validate: true }])
                    // The reading that follows goes to the worker as well.
                    expect(await readDocumentInvoice(pdf, xml, signal)).toEqual(
                        unsupported,
                    )
                    expect(asked[1]).toEqual(reading)
                    expect(asked[1]).not.toMatchObject({ validate: true })
                    expect(downloads()).toBe(1)
                    await expect(
                        validateDocumentInvoice(pdf, xml, AbortSignal.abort()),
                    ).rejects.toMatchObject({ name: 'AbortError' })
                    expect(asked).toHaveLength(2)
                    pdf.close()
                },
            ),
        )
    })

    test('the worker reads the XML that the page cannot', async () => {
        const asked: ViewerRequest[] = []
        await withRefusedReader(async (assetBaseUrl, downloads) =>
            withWorkers(
                (request) => {
                    if (request.type === 'open') return opened()
                    asked.push(request)
                    return readInWorker
                },
                async () => {
                    const pdf = await openPdf(file, { assetBaseUrl })
                    const { signal } = new AbortController()
                    expect(await readDocumentInvoice(pdf, xml, signal)).toEqual(
                        unsupported,
                    )
                    expect(asked).toEqual([
                        {
                            type: 'readInvoice',
                            xml,
                            limits: {
                                maxInputBytes: 32 * 1024 * 1024,
                                maxDepth: 64,
                                maxElements: 1_000_000,
                                maxAttributes: 1_000_000,
                            },
                        },
                    ])
                    // The page does not try its copy again.
                    expect(await readDocumentInvoice(pdf, xml, signal)).toEqual(
                        unsupported,
                    )
                    expect(asked).toHaveLength(2)
                    expect(downloads()).toBe(1)
                    await expect(
                        readDocumentInvoice(pdf, xml, AbortSignal.abort()),
                    ).rejects.toMatchObject({ name: 'AbortError' })
                    expect(asked).toHaveLength(2)
                    pdf.close()
                },
            ),
        )
    })

    test('a reading given up stops the worker, and the next one gets another', async () => {
        // Give up once the first worker has the XML. Before, while the page
        // still tries its own copy of the reader, the reading rejects with
        // the reason of the signal and no worker reads.
        const isReading = Promise.withResolvers<void>()
        await withRefusedReader(async (assetBaseUrl) =>
            withWorkers(
                (request, worker) => {
                    if (request.type === 'open') return opened()
                    if (worker !== 1) return readInWorker
                    // The first worker never answers.
                    isReading.resolve()
                    return new Event('idle')
                },
                async (terminated) => {
                    const pdf = await openPdf(file, { assetBaseUrl })
                    const controller = new AbortController()
                    const reading = readDocumentInvoice(
                        pdf,
                        xml,
                        controller.signal,
                    )
                    await Promise.race([isReading.promise, reading])
                    controller.abort()
                    await expect(reading).rejects.toMatchObject({
                        code: 'ABORTED',
                    })
                    expect(
                        await readDocumentInvoice(
                            pdf,
                            xml,
                            new AbortController().signal,
                        ),
                    ).toEqual(unsupported)
                    expect(terminated).toEqual([1])
                    pdf.close()
                },
            ),
        )
    })

    test('the bundled worker reads with the reader next to its script', async () => {
        const pdf = await openPdf(fixture('pdf/letterhead.pdf'))
        try {
            const reader = (pdf as InternalViewerDocument)[invoiceReader]!
            const json = await reader.read(xml, {
                maxInputBytes: xml.byteLength,
                maxDepth: 64,
                maxElements: 10_000,
                maxAttributes: 10_000,
            })
            expect(JSON.parse(json)).toMatchObject({
                status: 'ready',
                invoice: { number: { value: 'RE-2026-0042' } },
            })
            // It validates with the same module.
            const validation = await reader.read(
                xml,
                {
                    maxInputBytes: xml.byteLength,
                    maxDepth: 64,
                    maxElements: 10_000,
                    maxAttributes: 10_000,
                },
                { validate: true },
            )
            expect(JSON.parse(validation)).toMatchObject({
                status: 'valid',
                rules: 'EN 16931',
                findings: [],
            })
            // The document stays open beside the reader.
            expect((await pdf.renderPage(0)).width).toBeGreaterThan(0)
        } finally {
            pdf.close()
        }
    })

    test('the worker answers with a reading or an error', async () => {
        await withRefusedReader(async (assetBaseUrl) =>
            withWorkers(
                (request, worker) => {
                    if (request.type === 'open') return opened()
                    return worker === 1
                        ? { type: 'outline', items: [] }
                        : {
                              type: 'failed',
                              error: { name: 'Error', message: 'no reader' },
                          }
                },
                async () => {
                    const { signal } = new AbortController()
                    const pdf = await openPdf(file, { assetBaseUrl })
                    await expect(
                        readDocumentInvoice(pdf, xml, signal),
                    ).rejects.toThrow('Expected a reading of invoice data')
                    pdf.close()
                    const next = await openPdf(file, { assetBaseUrl })
                    await expect(
                        readDocumentInvoice(next, xml, signal),
                    ).rejects.toThrow('no reader')
                    next.close()
                },
            ),
        )
    })
})

/** Fails the test if anything starts a viewer worker. */
async function withoutWorkers(run: () => Promise<void>): Promise<void> {
    const { Worker } = globalThis
    globalThis.Worker = new Proxy(Worker, {
        construct() {
            throw new Error('A viewer worker started')
        },
    })
    try {
        await run()
    } finally {
        globalThis.Worker = Worker
    }
}

/** The text runs of each page. */
function pageTexts(document: PdfViewerDocument) {
    return Promise.all(
        Array.from({ length: document.pageCount }, async (_, index) =>
            (await document.getPageContent(index)).text.map(({ text }) => text),
        ),
    )
}

async function openXml(
    source: Parameters<typeof openViewerSource>[0],
    assetBaseUrl?: string,
): Promise<ViewerXmlFile> {
    const result = await openViewerSource(source, { assetBaseUrl })
    if (!('xml' in result)) throw new Error('Expected XML')
    return result
}

describe('a source of XML', () => {
    const xml = new Uint8Array(fixture('zugferd/factur-x.xml'))
    const limits = {
        maxInputBytes: 32 * 1024 * 1024,
        maxDepth: 64,
        maxElements: 1_000_000,
        maxAttributes: 1_000_000,
    }
    function read(
        source: ViewerXmlFile,
        signal = new AbortController().signal,
    ) {
        return readDocumentInvoice(
            xmlInvoiceDocument(source, 'invoice.xml'),
            xml,
            signal,
        )
    }

    test('opens and reads on the page without a worker or the PDF engine', async () => {
        await withoutWorkers(async () => {
            const source = await openXml(new Blob([xml]))
            expect(new Uint8Array(await source.xml.arrayBuffer())).toEqual(xml)
            expect(await read(source)).toMatchObject({
                status: 'ready',
                invoice: { number: { value: 'RE-2026-0042' } },
            })
            const document = xmlInvoiceDocument(source, 'RE-42.xml')
            expect(
                await validateDocumentInvoice(
                    document,
                    xml,
                    new AbortController().signal,
                ),
            ).toMatchObject({ status: 'valid', findings: [] })
            expect(await document.getInvoiceFile()).toEqual({
                name: 'RE-42.xml',
                xml: source.xml,
            })
            // openPdf() still reads every source as a PDF.
            await expect(openPdf(xml)).rejects.toThrow(
                'A viewer worker started',
            )
        })
    })

    test('reads in a worker of its own where the page cannot', async () => {
        const asked: ViewerRequest[] = []
        await withRefusedReader(async (assetBaseUrl, downloads) =>
            withWorkers(
                (request, worker) => {
                    asked.push(request)
                    // The second worker never answers.
                    return worker === 2
                        ? new Event('idle')
                        : {
                              type: 'invoiceReading',
                              json: JSON.stringify({ status: 'unsupported' }),
                          }
                },
                async (terminated) => {
                    const source = await openXml(xml, assetBaseUrl)
                    expect(await read(source)).toEqual({
                        status: 'unsupported',
                    })
                    // Only the reading, and the worker ends with it.
                    expect(asked).toEqual([
                        { type: 'readInvoice', xml, limits },
                    ])
                    expect(terminated).toEqual([1])
                    expect(downloads()).toBe(1)

                    const controller = new AbortController()
                    const reading = read(source, controller.signal)
                    await Bun.sleep(10)
                    controller.abort()
                    await expect(reading).rejects.toMatchObject({
                        code: 'ABORTED',
                    })
                    expect(terminated).toEqual([1, 2])
                    await expect(
                        read(source, AbortSignal.abort()),
                    ).rejects.toMatchObject({ name: 'AbortError' })
                    expect(asked).toHaveLength(2)

                    // A worker of its own validates, and ends with it too.
                    expect(
                        await validateDocumentInvoice(
                            xmlInvoiceDocument(source, 'invoice.xml'),
                            xml,
                            new AbortController().signal,
                        ),
                    ).toEqual({ status: 'unsupported' })
                    expect(asked[2]).toEqual({
                        type: 'readInvoice',
                        xml,
                        limits,
                        validate: true,
                    })
                    expect(terminated).toEqual([1, 2, 3])
                },
            ),
        )
    })

    test('stops the engine that a URL named .pdf started for XML', async () => {
        const server = Bun.serve({
            port: 0,
            fetch: () =>
                new Response(xml, {
                    headers: { 'content-type': 'application/pdf' },
                }),
        })
        try {
            // A path that names no PDF waits for the first bytes.
            await withoutWorkers(async () => {
                const source = await openXml(
                    new URL('/api/invoices/42', server.url).href,
                )
                expect(source.xml.size).toBe(xml.byteLength)
            })
            await withWorkers(
                () => new Error('Only the engine starts'),
                async (terminated) => {
                    const source = await openXml(
                        new URL('/scans/RE-42.PDF?copy=1', server.url).href,
                    )
                    expect(
                        new Uint8Array(await source.xml.arrayBuffer()),
                    ).toEqual(xml)
                    // The engine started while the file downloaded and ended.
                    expect(terminated).toEqual([1])
                },
            )
        } finally {
            await server.stop(true)
        }
    })

    test('the bundled worker reads without opening a document', async () => {
        const source = await openXml(new Blob([xml]))
        const json = await source.reader.read(xml, limits)
        expect(JSON.parse(json)).toMatchObject({
            status: 'ready',
            invoice: { number: { value: 'RE-2026-0042' } },
        })
    })

    test('writes the PDF of its invoice in a worker of its own', async () => {
        const layout: ViewerLayoutInput = {
            ir: new Blob(['{}']),
            assets: [],
            fonts: [],
            hasDefaultFonts: true,
            fontFallback: [],
        }
        const pdf = new Blob(['%PDF-1.7'], { type: 'application/pdf' })
        const asked: ViewerRequest[] = []
        await withWorkers(
            (request, worker) => {
                asked.push(request)
                // The second worker never answers, the third fails.
                if (worker === 2) return new Event('idle')
                if (worker === 3)
                    return {
                        type: 'failed',
                        error: { name: 'Error', message: 'no writer' },
                    }
                return { type: 'exported', pdf }
            },
            async (terminated) => {
                const source = await openXml(new Blob([xml]))
                expect(await source.write(layout)).toBe(pdf)
                // Only the layout, and the worker ends with it.
                expect(asked).toEqual([{ type: 'writeLayout', layout }])
                expect(terminated).toEqual([1])

                const controller = new AbortController()
                const writing = source.write(layout, {
                    signal: controller.signal,
                })
                await Bun.sleep(10)
                controller.abort()
                await expect(writing).rejects.toMatchObject({
                    code: 'ABORTED',
                })
                expect(terminated).toEqual([1, 2])
                await expect(source.write(layout)).rejects.toThrow('no writer')
                expect(terminated).toEqual([1, 2, 3])
                await expect(
                    source.write(layout, { signal: AbortSignal.abort() }),
                ).rejects.toMatchObject({ code: 'ABORTED' })
                expect(asked).toHaveLength(3)
            },
        )
    })

    test.each(['en', 'de'] as const)(
        'the bundled worker writes the PDF that renderXmlInvoice() renders in %s',
        async (locale) => {
            const source = await openXml(new Blob([xml]))
            const name = 'RE-2026-0042.xml'
            const layout = await xmlInvoiceLayout(
                { name, xml: source.xml },
                await read(source),
                { locale },
            )
            const [written, rendered] = await Promise.all([
                source.write(layout).then(openPdf),
                renderXmlInvoice(xml, { fileName: name, locale }).then(
                    (bytes) => openPdf(bytes),
                ),
            ])
            try {
                const [text, expected, invoice] = await Promise.all([
                    pageTexts(written),
                    pageTexts(rendered),
                    written.getInvoiceFile(),
                ])
                expect(text).toEqual(expected)
                expect(text.flat().join(' ')).toContain(name)
                // A view of the XML, not an electronic invoice.
                expect(invoice).toBeUndefined()
            } finally {
                written.close()
                rendered.close()
            }
        },
    )
})

/** Serves `bytes` in the ranges that a viewer asks for, and lists them. */
function serveRanges(bytes: Uint8Array) {
    const ranges: string[] = []
    const server = Bun.serve({
        port: 0,
        fetch(request) {
            const range = request.headers.get('range')
            const headers = {
                'accept-ranges': 'bytes',
                etag: '"1"',
                'content-type': 'application/pdf',
            }
            if (range === null)
                return new Response(new Uint8Array(bytes), {
                    headers: {
                        ...headers,
                        'content-length': String(bytes.length),
                    },
                })
            ranges.push(range)
            const [, from, to] = /bytes=(\d+)-(\d+)/.exec(range)!
            const end = Math.min(Number(to), bytes.length - 1)
            return new Response(bytes.slice(Number(from), end + 1), {
                status: 206,
                headers: {
                    ...headers,
                    'content-range': `bytes ${from}-${end}/${bytes.length}`,
                },
            })
        },
    })
    return { ranges, server }
}

describe('a file that arrives in parts', () => {
    test('opens before all of it is there and saves all of it', async () => {
        const bytes = await large()
        const { ranges, server } = serveRanges(bytes)
        try {
            const url = new URL('/large.pdf', server.url)
            const pdf = await openPdf(url)
            expect(pdf.pageCount).toBe(1)
            const frame = await pdf.renderPage(0)
            expect(frame.rgba.some((value) => value !== 255)).toBe(true)
            const invoice = await pdf.getInvoiceFile()
            expect(await invoice?.xml.text()).toBe(
                new TextDecoder().decode(fixture('zugferd/factur-x.xml')),
            )
            expect(ranges.length).toBeGreaterThan(0)
            const saved = await (await pdf.getPdfBlob()).bytes()
            expect(Buffer.compare(saved, bytes)).toBe(0)
            pdf.close()
        } finally {
            await server.stop(true)
        }
    })

    test('opens an encrypted file that needs no password', async () => {
        const source = await PDF.load(fixture('pdf/letterhead.pdf'))
        source.addAttachment('data.bin', randomBytes(3_000_000))
        source.setProtection({ ownerPassword: 'chefin' })
        const bytes = await source.save()
        const { ranges, server } = serveRanges(bytes)
        try {
            const pdf = await openPdf(new URL('/owned.pdf', server.url))
            expect(ranges.length).toBeGreaterThan(0)
            expect(pdf.isEncrypted).toBe(true)
            const { rgba } = await pdf.renderPage(0)
            expect(rgba.some((value) => value !== 255)).toBe(true)
            const saved = await (await pdf.getPdfBlob()).bytes()
            expect(Buffer.compare(saved, bytes)).toBe(0)
            pdf.close()
        } finally {
            await server.stop(true)
        }
    })

    test('loads the rest of a small file once the first page is there', async () => {
        const pdf = await PDF.load(fixture('pdf/letterhead.pdf'))
        pdf.addAttachment('data.bin', randomBytes(300_000))
        const bytes = await pdf.save()
        const { ranges, server } = serveRanges(bytes)
        try {
            const complete = Promise.withResolvers<void>()
            const document = await openPdf(new URL('/small.pdf', server.url), {
                onProgress({ loaded, total }) {
                    if (loaded === total) complete.resolve()
                },
            })
            const before = ranges.length
            await document.renderPage(0)
            await complete.promise
            expect(ranges.length).toBeGreaterThan(before)
            const requests = ranges.length
            const saved = await (await document.getPdfBlob()).bytes()
            expect(Buffer.compare(saved, bytes)).toBe(0)
            expect(ranges).toHaveLength(requests)
            document.close()
        } finally {
            await server.stop(true)
        }
    })
})
