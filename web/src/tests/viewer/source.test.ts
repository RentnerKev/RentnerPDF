import { afterEach, expect, mock, spyOn, test } from 'bun:test'
import { snapshot } from '../../viewer/source.ts'

afterEach(() => mock.restore())

const endpoint = 'https://files.example.test/invoice.pdf'
const limit = 128 * 1024 * 1024

test('keeps Blobs and Files by identity and snapshots only the given byte view', async () => {
    const blob = new Blob(['PDF'])
    const file = new File([blob], 'invoice.pdf')
    const [existingBlob, existingFile] = await Promise.all([
        snapshot(blob),
        snapshot(file),
    ])
    expect('pdf' in existingBlob && existingBlob.pdf).toBe(blob)
    expect('pdf' in existingFile && existingFile.pdf).toBe(file)

    const bytes = new TextEncoder().encode('_PDF_')
    const pending = snapshot(bytes.subarray(1, -1))
    bytes.fill(0)
    const source = await pending
    expect('pdf' in source && (await source.pdf.text())).toBe('PDF')
    await expect(snapshot(new Blob())).rejects.toMatchObject({
        code: 'INVALID_DOCUMENT',
    })
})

test('downloads URL objects, blob URLs, and paths relative to the browser document', async () => {
    const fetchPdf = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response('PDF'))
        .mockResolvedValueOnce(new Response('PDF'))
        .mockResolvedValueOnce(new Response('PDF'))
    const scope = globalThis as { document?: { baseURI: string } }
    const previousDocument = scope.document
    const blobUrl = 'blob:https://files.example.test/fake-object-url'
    scope.document = { baseURI: 'https://app.example.test/previews/' }
    try {
        const sources = await Promise.all([
            snapshot(new URL(endpoint)),
            snapshot(blobUrl),
            snapshot('invoice.pdf'),
        ])
        const contents = await Promise.all(
            sources.map((source) => 'pdf' in source && source.pdf.text()),
        )
        expect(contents).toEqual(['PDF', 'PDF', 'PDF'])
    } finally {
        if (previousDocument === undefined) delete scope.document
        else scope.document = previousDocument
    }
    expect(fetchPdf.mock.calls.map(([url]) => url)).toEqual([
        endpoint,
        blobUrl,
        'https://app.example.test/previews/invoice.pdf',
    ])
})

test('rejects empty and unsafe PDF URLs before fetching', async () => {
    const fetchPdf = spyOn(globalThis, 'fetch')
    await Promise.all(
        ['', 'file:///invoice.pdf', 'data:application/pdf,PDF'].map((source) =>
            expect(snapshot(source)).rejects.toMatchObject({
                code: 'INVALID_DOCUMENT',
            }),
        ),
    )
    expect(fetchPdf).not.toHaveBeenCalled()
})

test('cancels HTTP errors and oversized declared downloads before reading', async () => {
    const fetchPdf = spyOn(globalThis, 'fetch')
    const pull = mock(() => {})
    const cancel = mock(() => {})
    const response = (init: ResponseInit) =>
        new Response(
            new ReadableStream({ pull, cancel }, { highWaterMark: 0 }),
            init,
        )
    fetchPdf
        .mockResolvedValueOnce(response({ status: 404 }))
        .mockResolvedValueOnce(
            response({ headers: { 'Content-Length': String(limit + 1) } }),
        )
    await expect(snapshot(endpoint)).rejects.toMatchObject({
        code: 'INVALID_DOCUMENT',
        message: 'PDF download failed (HTTP 404)',
    })
    await expect(snapshot(endpoint)).rejects.toMatchObject({
        code: 'LIMIT_EXCEEDED',
    })
    expect(pull).not.toHaveBeenCalled()
    expect(cancel).toHaveBeenCalledTimes(2)
})

test('enforces the actual streamed size when Content-Length understates it', async () => {
    const chunk = new Uint8Array(1024 * 1024)
    const cancel = mock(() => {})
    const pull = mock(
        (
            controller: ReadableStreamDefaultController<
                Uint8Array<ArrayBuffer>
            >,
        ) => controller.enqueue(chunk),
    )
    const stream = new ReadableStream({ pull, cancel }, { highWaterMark: 0 })
    spyOn(globalThis, 'fetch').mockResolvedValue(
        new Response(stream, { headers: { 'Content-Length': '1' } }),
    )
    await expect(snapshot(endpoint)).rejects.toMatchObject({
        code: 'LIMIT_EXCEEDED',
    })
    expect(pull).toHaveBeenCalledTimes(129)
    expect(cancel).toHaveBeenCalledTimes(1)
})

test('honors abort before fetching and cancels a download waiting for body bytes', async () => {
    const started = Promise.withResolvers<void>()
    const cancel = mock(() => {})
    const body = new ReadableStream(
        { pull: () => started.resolve(), cancel },
        { highWaterMark: 0 },
    )
    const fetchPdf = spyOn(globalThis, 'fetch').mockResolvedValue(
        new Response(body),
    )
    const controller = new AbortController()
    const aborted = AbortSignal.abort()
    await expect(snapshot(endpoint, aborted)).rejects.toMatchObject({
        code: 'ABORTED',
    })
    expect(fetchPdf).not.toHaveBeenCalled()

    const pending = snapshot(endpoint, controller.signal)
    await started.promise
    expect(fetchPdf).toHaveBeenCalledWith(endpoint, {
        signal: controller.signal,
    })
    controller.abort()
    await expect(pending).rejects.toMatchObject({ code: 'ABORTED' })
    expect(cancel).toHaveBeenCalledTimes(1)
})

test('aborts a fetch still waiting for HTTP headers', async () => {
    const requested = Promise.withResolvers<void>()
    const response = Promise.withResolvers<Response>()
    await using server = Bun.serve({
        port: 0,
        hostname: '127.0.0.1',
        fetch() {
            requested.resolve()
            return response.promise
        },
    })
    const controller = new AbortController()
    const pending = snapshot(server.url, controller.signal)
    try {
        await requested.promise
        controller.abort('source replaced')
        await expect(pending).rejects.toMatchObject({
            code: 'ABORTED',
            cause: 'source replaced',
        })
    } finally {
        response.resolve(new Response('PDF'))
    }
})
