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
import { openPdf, preloadPdfViewer } from '../../viewer/core.ts'
import type { ViewerRequest } from '../../viewer/Types/protocol.ts'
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

let requests: string[] = []
let answer: (request: Request) => Response | Promise<Response>
const page = globalThis as { document?: { readonly baseURI: string } }
const { Worker } = globalThis
let server: ReturnType<typeof Bun.serve>
let url: string

beforeAll(() => {
    globalThis.Worker = PreparedWorker as unknown as typeof Worker
    server = Bun.serve({
        port: 0,
        fetch(request) {
            const { pathname } = new URL(request.url)
            requests.push(
                [pathname, request.headers.get('range')]
                    .filter(Boolean)
                    .join(' '),
            )
            return answer(request)
        },
    })
    url = new URL('invoice.pdf', server.url).href
})
beforeEach(() => {
    jest.useFakeTimers()
    page.document = { baseURI: server.url.href }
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

const files = () => requests.filter((request) => request.includes('.pdf'))
const head = '/invoice.pdf bytes=0-262143'

test('a viewer takes over the worker and the first response', async () => {
    preloadPdfViewer('/invoice.pdf')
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
    const other = new URL('other.pdf', server.url).href
    preloadPdfViewer(url)
    const opened = await openPdf(other)
    const whole = await openPdf(url, { rangeRequests: false })
    expect(files()).toEqual([head, '/other.pdf bytes=0-262143', '/invoice.pdf'])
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
        preloadPdfViewer('/first.pdf')
        preloadPdfViewer('/second.pdf')
        expect(signals.map((signal) => signal?.aborted)).toEqual([true, false])
        jest.advanceTimersByTime(tooLong)
        expect(signals.map((signal) => signal?.aborted)).toEqual([true, true])
        expect(workers.map(({ isTerminated }) => isTerminated)).toEqual([true])

        const opened = await openPdf(new URL('second.pdf', server.url))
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

    for (const source of ['https://', 'blob:https://example.com/1', 'data:,'])
        expect(preloadPdfViewer(source)).toBeUndefined()
    expect(preloadPdfViewer(url, { assetBaseUrl: 'http://' })).toBeUndefined()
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

test('does nothing on a server', () => {
    delete page.document
    preloadPdfViewer(url)
    expect(workers).toEqual([])
    expect(requests).toEqual([])
})
