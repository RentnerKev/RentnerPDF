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

test('reports progress with an accurate final size for unknown-length downloads', async () => {
    const stream = new ReadableStream({
        start(controller) {
            controller.enqueue(Uint8Array.of(1, 2))
            controller.enqueue(Uint8Array.of(3))
            controller.close()
        },
    })
    spyOn(globalThis, 'fetch').mockResolvedValue(new Response(stream))
    const events: { loaded: number; total?: number }[] = []
    await snapshot(endpoint, undefined, undefined, {
        onProgress: (event) => events.push(event),
    })
    expect(events[0]?.loaded).toBeGreaterThan(0)
    expect(events.at(-1)).toEqual({ loaded: 3, total: 3 })
    expect(
        events.every(
            (item, i) => i === 0 || item.loaded >= events[i - 1]!.loaded,
        ),
    ).toBe(true)
})

test('falls back to a complete download if partial metadata is hidden', async () => {
    const fetchPdf = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response('part', { status: 206 }))
        .mockResolvedValueOnce(
            new Response('whole', { headers: { 'Content-Length': '5' } }),
        )
    const onRanges = mock(() => {})
    const onProgress = mock(() => {})
    const input = await snapshot(endpoint, undefined, undefined, {
        onRanges,
        onProgress,
    })
    expect('pdf' in input && (await input.pdf.text())).toBe('whole')
    expect(fetchPdf.mock.calls[0]?.[1]?.headers).toEqual({
        Range: 'bytes=0-262143',
    })
    expect(fetchPdf.mock.calls[1]?.[1]?.headers).toBeUndefined()
    expect(onRanges).not.toHaveBeenCalled()
    expect(onProgress).toHaveBeenLastCalledWith({ loaded: 5, total: 5 })
})

const part = (first: number, total: number, etag: string) =>
    new Response(new Uint8Array(262144), {
        status: 206,
        headers: {
            'Content-Range': `bytes ${first}-${first + 262143}/${total}`,
            ETag: etag,
        },
    })

test('rejects excessive totals and never assembles bytes from two revisions', async () => {
    spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(part(0, limit + 1, '"one"'))
        .mockResolvedValueOnce(part(0, 1048576, '"two"'))
        .mockResolvedValueOnce(part(786432, 1048576, '"three"'))
    const onRanges = mock(() => {})
    const open = () => snapshot(endpoint, undefined, undefined, { onRanges })
    await expect(open()).rejects.toMatchObject({ code: 'LIMIT_EXCEEDED' })
    await expect(open()).rejects.toThrow('inconsistent byte range')
    expect(onRanges).not.toHaveBeenCalled()
})

test('joins short ranges into a complete file and validates every response length', async () => {
    const length = 262147
    const head = () =>
        new Response(new Uint8Array(262144), {
            status: 206,
            headers: {
                ETag: '"same"',
                'Content-Range': `bytes 0-262143/${length}`,
            },
        })
    const tail = (bytes: string) =>
        new Response(bytes, {
            status: 206,
            headers: {
                ETag: '"same"',
                'Content-Range': `bytes 262144-262146/${length}`,
            },
        })
    spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(head())
        .mockResolvedValueOnce(tail('abc'))
        .mockResolvedValueOnce(head())
        .mockResolvedValueOnce(tail('ab'))
    const onRanges = mock(() => {})
    const open = () => snapshot(endpoint, undefined, undefined, { onRanges })
    const input = await open()
    expect('pdf' in input && input.pdf.size).toBe(length)
    expect(onRanges).not.toHaveBeenCalled()
    await expect(open()).rejects.toThrow('Incomplete PDF range')
})
