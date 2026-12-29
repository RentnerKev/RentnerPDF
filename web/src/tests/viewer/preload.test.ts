// What `preloadPdfViewer()` starts, and how a viewer takes it over.
import {
    afterAll,
    afterEach,
    beforeAll,
    beforeEach,
    expect,
    jest,
    spyOn,
    test,
} from 'bun:test'
import { expectPdf, openViewerSource } from '../../viewer/client.ts'
import { openPdf, preloadPdfViewer } from '../../viewer/core.ts'
import type { ViewerRequest } from '../../viewer/Types/protocol.types.ts'
import { fixture } from '../fixtures.ts'

const pdf = fixture('pdf/letterhead.pdf')
/** Longer than an unused preload waits. */
const tooLong = 30_001

let workers: PreparedWorker[] = []
class PreparedWorker extends EventTarget {
    readonly requests: string[] = []
    isTerminated = false
    constructor(readonly url: URL) {
        super()
        workers.push(this)
    }
    postMessage({ type }: ViewerRequest) {
        this.requests.push(type)
        if (type !== 'open') return
        const data = {
            type: 'opened',
            encrypted: false,
            sizes: new Float64Array([100, 200]),
        }
        queueMicrotask(() =>
            this.dispatchEvent(new MessageEvent('message', { data })),
        )
    }
    terminate() {
        this.isTerminated = true
    }
}

// Each test has a folder of its own: a request that a test has dropped can
// still arrive during the next one.
let run = 0
let requests: string[] = []
let answer: (request: Request) => Response | Promise<Response>
const page = globalThis as { document?: { readonly baseURI: string } }
const { Worker } = globalThis
let server: ReturnType<typeof Bun.serve>
let folder: string
let url: string

beforeAll(() => {
    globalThis.Worker = PreparedWorker as unknown as typeof Worker
    server = Bun.serve({
        port: 0,
        fetch(request) {
            if (!request.url.startsWith(folder)) return new Response()
            const file = request.url.slice(folder.length)
            requests.push(
                [file, request.headers.get('range')].filter(Boolean).join(' '),
            )
            return answer(request)
        },
    })
})
beforeEach(() => {
    jest.useFakeTimers()
    folder = new URL(`${++run}/`, server.url).href
    url = `${folder}invoice.pdf`
    page.document = { baseURI: folder }
    workers = []
    requests = []
    answer = () => new Response(new Uint8Array(pdf))
})
afterEach(() => {
    // Drops what a test has left for no viewer.
    jest.advanceTimersByTime(tooLong)
    jest.useRealTimers()
    delete page.document
})
afterAll(async () => {
    globalThis.Worker = Worker
    await server.stop(true)
})

function files() {
    return requests.filter((request) => request.includes('.pdf'))
}
const head = 'invoice.pdf bytes=0-65535'

test('a viewer takes over the worker and the first response', async () => {
    preloadPdfViewer('invoice.pdf')
    // The next call for the same file has nothing to add.
    preloadPdfViewer(new URL(url))
    expect(workers).toHaveLength(1)

    const first = await openPdf(url)
    expect(files()).toEqual([head])
    expect(workers).toHaveLength(1)
    expect(workers[0]?.requests.at(-1)).toBe('open')

    // Both serve one viewer. The next one starts its own.
    const second = await openPdf(url)
    expect(files()).toEqual([head, head])
    expect(workers).toHaveLength(2)

    jest.advanceTimersByTime(tooLong)
    expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([
        false,
        false,
    ])
    first.close()
    second.close()
})

test('without a file, the worker waits for any PDF', async () => {
    preloadPdfViewer()
    expect(files()).toEqual([])
    const opened = await openPdf(pdf)
    expect(workers).toHaveLength(1)
    opened.close()
})

test('a viewer with other options loads its own files', async () => {
    const other = `${folder}other.pdf`
    preloadPdfViewer(url)
    const opened = await openPdf(other)
    const whole = await openPdf(url, { rangeRequests: false })
    expect(files()).toEqual([head, 'other.pdf bytes=0-65535', 'invoice.pdf'])
    opened.close()
    whole.close()

    const assetBaseUrl = new URL('assets/', server.url)
    preloadPdfViewer(url, { assetBaseUrl, rangeRequests: false })
    expect(workers).toHaveLength(3)
    expect(workers[2]?.url.pathname).toBe(
        '/assets/wasm/pkg/rentnerpdf_viewer.js',
    )
    const packaged = await openPdf(pdf)
    expect(workers).toHaveLength(4)
    packaged.close()
    const copied = await openPdf(url, { assetBaseUrl, rangeRequests: false })
    expect(workers).toHaveLength(4)
    expect(files()).toHaveLength(4)
    copied.close()
})

test('only the last file waits, and no longer than 30 seconds', async () => {
    const signals: (AbortSignal | null | undefined)[] = []
    const { fetch } = globalThis
    const fetching = spyOn(globalThis, 'fetch').mockImplementation(((
        input: string,
        init?: RequestInit,
    ) => {
        if (input.endsWith('.pdf')) signals.push(init?.signal)
        return fetch(input, init)
    }) as typeof fetch)
    try {
        preloadPdfViewer('first.pdf')
        preloadPdfViewer('second.pdf')
        expect(signals.map((signal) => signal?.aborted)).toEqual([true, false])
        jest.advanceTimersByTime(tooLong)
        expect(signals.map((signal) => signal?.aborted)).toEqual([true, true])
        expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([true])

        const opened = await openPdf(`${folder}second.pdf`)
        expect(workers).toHaveLength(2)
        expect(signals).toHaveLength(3)
        opened.close()
    } finally {
        fetching.mockRestore()
    }
})

test('a failed preload leaves everything to the viewer', async () => {
    answer = () => new Response('sign in first', { status: 401 })
    preloadPdfViewer(url)
    workers[0]?.dispatchEvent(new Event('error', { cancelable: true }))
    expect(workers[0]?.isTerminated).toBe(true)
    await expect(openPdf(url)).rejects.toThrow('PDF download failed (HTTP 401)')
    expect(files()).toEqual([head, head])

    preloadPdfViewer(url)
    answer = () => new Response(new Uint8Array(pdf))
    const opened = await openPdf(url)
    opened.close()

    const { fetch } = globalThis
    const fetching = spyOn(globalThis, 'fetch').mockImplementation(fetch)
    try {
        for (const source of [
            'https://',
            'blob:https://example.com/1',
            'data:,',
        ])
            expect(preloadPdfViewer(source)).toBeUndefined()
        expect(
            preloadPdfViewer(url, { assetBaseUrl: 'http://' }),
        ).toBeUndefined()
        expect(
            fetching.mock.calls.filter(
                ([input]) =>
                    typeof input === 'string' && input.endsWith('.pdf'),
            ),
        ).toEqual([])
    } finally {
        fetching.mockRestore()
    }
})

test('a file whose connection broke while it waited is loaded again', async () => {
    let isBroken = true
    const broken = Promise.withResolvers<void>()
    const { fetch } = globalThis
    const fetching = spyOn(globalThis, 'fetch').mockImplementation((async (
        input: string,
        init?: RequestInit,
    ) => {
        const response = await fetch(input, init)
        if (!isBroken) return response
        await response.body?.cancel()
        const body = new ReadableStream({
            start: (controller) => controller.error(new TypeError('reset')),
        })
        broken.resolve()
        return new Response(body, { headers: response.headers })
    }) as typeof fetch)
    try {
        preloadPdfViewer(url)
        await broken.promise
        isBroken = false
        const opened = await openPdf(url)
        expect(files()).toEqual([head, head])
        opened.close()

        // The request of the viewer itself is the last one.
        isBroken = true
        preloadPdfViewer(url)
        await expect(openPdf(url)).rejects.toMatchObject({
            code: 'INVALID_DOCUMENT',
        })
        expect(files()).toHaveLength(4)
    } finally {
        fetching.mockRestore()
    }
})

test('a file that is not a PDF is reported without another request', async () => {
    answer = () => new Response(new Uint8Array())
    preloadPdfViewer(url)
    await expect(openPdf(url)).rejects.toMatchObject({
        code: 'INVALID_DOCUMENT',
    })
    expect(files()).toEqual([head])
})

test('a signal drops the file that waits, but not the worker', async () => {
    const account = new AbortController()
    const { signal } = account
    const started = Promise.withResolvers<void>()
    answer = () => {
        started.resolve()
        return new Response(new Uint8Array(pdf))
    }
    preloadPdfViewer(url)
    preloadPdfViewer(url, { signal })
    await started.promise
    answer = () => new Response('signed out', { status: 403 })
    account.abort()
    await expect(openPdf(url)).rejects.toThrow('PDF download failed (HTTP 403)')
    expect(files()).toEqual([head, head])

    // An aborted signal starts nothing but the viewer.
    preloadPdfViewer(url, { signal })
    expect(files()).toHaveLength(2)
    answer = () => new Response(new Uint8Array(pdf))
    const count = workers.length
    const opened = await openPdf(url)
    expect(workers).toHaveLength(count)
    opened.close()
})

test('a signal does not stop a viewer that has the file', async () => {
    const account = new AbortController()
    preloadPdfViewer(url, { signal: account.signal })
    const opened = await openPdf(url)
    preloadPdfViewer('next.pdf')
    account.abort()
    const next = await openPdf(`${folder}next.pdf`)
    expect(files()).toEqual([head, 'next.pdf bytes=0-65535'])
    opened.close()
    next.close()
})

test('a viewer that closes stops the preloaded request', async () => {
    const waiting = Promise.withResolvers<Response>()
    const started = Promise.withResolvers<Request>()
    answer = (request) => {
        started.resolve(request)
        return waiting.promise
    }
    preloadPdfViewer(url)
    const { signal } = await started.promise
    const controller = new AbortController()
    const opening = openPdf(url, { signal: controller.signal })
    controller.abort()
    await expect(opening).rejects.toMatchObject({ code: 'ABORTED' })
    expect(files()).toEqual([head])
    waiting.resolve(new Response())
    expect(signal).toBeDefined()
})

test('PdfViewer starts its worker and its file while it renders', async () => {
    expectPdf(url, undefined)
    // React can render a component twice before its effects run.
    expectPdf(url, undefined)
    expect(workers).toHaveLength(1)
    const opened = await openViewerSource(url, {})
    expect('pageCount' in opened).toBe(true)
    expect(files()).toEqual([head])
    expect(workers).toHaveLength(1)
    if ('close' in opened) opened.close()

    expectPdf(url, undefined, false)
    const whole = await openViewerSource(url, { rangeRequests: false })
    expect(files()).toEqual([head, 'invoice.pdf'])
    if ('close' in whole) whole.close()
})

test('a viewer that never opens its file leaves nothing behind', () => {
    expectPdf(url, undefined)
    jest.advanceTimersByTime(tooLong)
    expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([true])
})

test('PdfViewer leaves what waits for another viewer', async () => {
    preloadPdfViewer('first.pdf')
    expectPdf(url, undefined)
    expect(workers).toHaveLength(1)
    const first = await openPdf(`${folder}first.pdf`)
    const second = await openViewerSource(url, {})
    expect(files()).toEqual(['first.pdf bytes=0-65535', head])
    expect(workers).toHaveLength(2)
    first.close()
    if ('close' in second) second.close()
})

test('XML drops the worker that PdfViewer started, but no other', async () => {
    answer = () => new Response('<?xml version="1.0"?><Invoice/>')
    const invoice = `${folder}api/invoices/7`
    expectPdf(invoice, undefined)
    expect('xml' in (await openViewerSource(invoice, {}))).toBe(true)
    expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([true])
    expect(requests.filter((request) => request.startsWith('api/'))).toEqual([
        'api/invoices/7 bytes=0-65535',
    ])

    // Another viewer still waits for the worker.
    expectPdf(url, undefined)
    await openViewerSource(invoice, {})
    await openViewerSource(new Blob(['<?xml version="1.0"?><Invoice/>']), {})
    expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([
        true,
        false,
    ])
    jest.advanceTimersByTime(tooLong)
    workers = []

    // The worker of a preload waits for the next PDF.
    expectPdf(invoice, undefined)
    preloadPdfViewer()
    await openViewerSource(invoice, {})
    expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([false])
})

test('does nothing on a server', () => {
    delete page.document
    preloadPdfViewer(url)
    expectPdf(url, undefined)
    expect(workers).toEqual([])
    expect(requests).toEqual([])
})
