import { afterEach, describe, expect, mock, spyOn, test } from 'bun:test'
import type { PdfRanges } from '../../viewer/ranges.ts'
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
    function response(init: ResponseInit) {
        return new Response(
            new ReadableStream({ pull, cancel }, { highWaterMark: 0 }),
            init,
        )
    }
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

test('does not wait for the code of a layout after an abort', async () => {
    const controller = new AbortController()
    let isRead = false
    const pending = snapshot(
        {
            document: { pages: [] },
            get fonts() {
                isRead = true
                return []
            },
        },
        controller.signal,
    )
    controller.abort('source replaced')
    await expect(pending).rejects.toMatchObject({
        code: 'ABORTED',
        cause: 'source replaced',
    })
    await import('../../viewer/layout-source.ts')
    expect(isRead).toBe(false)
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
        Range: 'bytes=0-65535',
    })
    expect(fetchPdf.mock.calls[1]?.[1]?.headers).toBeUndefined()
    expect(onRanges).not.toHaveBeenCalled()
    expect(onProgress).toHaveBeenLastCalledWith({ loaded: 5, total: 5 })
})

function part(first: number, total: number, etag: string) {
    return new Response(new Uint8Array(65536), {
        status: 206,
        headers: {
            'Content-Range': `bytes ${first}-${first + 65535}/${total}`,
            ETag: etag,
        },
    })
}

test.each([undefined, 'W/"one"', '"one", "two"', '"incomplete'])(
    'downloads one complete revision when Last-Modified is shared and the ETag is %s',
    async (etag) => {
        const headers = new Headers({
            'Last-Modified': 'Mon, 14 Dec 2026 10:00:00 GMT',
            'Content-Range': 'bytes 0-65535/65539',
        })
        if (etag) headers.set('ETag', etag)
        const fetchPdf = spyOn(globalThis, 'fetch')
            .mockResolvedValueOnce(
                new Response(new Uint8Array(65536), { status: 206, headers }),
            )
            .mockResolvedValueOnce(new Response(new Uint8Array(65539).fill(1)))
        const onRanges = mock(() => {})
        const input = await snapshot(endpoint, undefined, undefined, {
            onRanges,
        })
        expect(fetchPdf.mock.calls[1]?.[1]?.headers).toBeUndefined()
        expect(onRanges).not.toHaveBeenCalled()
        expect('pdf' in input && input.pdf.size).toBe(65539)
        expect(
            'pdf' in input && (await input.pdf.bytes()).every((b) => b === 1),
        ).toBe(true)
    },
)

test('rejects excessive totals and never assembles bytes from two revisions', async () => {
    spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(part(0, limit + 1, '"one"'))
        .mockResolvedValueOnce(part(0, 1048576, '"two"'))
        .mockResolvedValueOnce(part(983040, 1048576, '"three"'))
    const onRanges = mock(() => {})
    function open() {
        return snapshot(endpoint, undefined, undefined, { onRanges })
    }
    await expect(open()).rejects.toMatchObject({ code: 'LIMIT_EXCEEDED' })
    await expect(open()).rejects.toThrow('inconsistent byte range')
    expect(onRanges).not.toHaveBeenCalled()
})

test('rejects ranges redirected to different PDF resources with the same ETag', async () => {
    let redirects = 0
    await using server = Bun.serve({
        port: 0,
        hostname: '127.0.0.1',
        fetch(request) {
            const url = new URL(request.url)
            if (url.pathname === '/invoice.pdf')
                return Response.redirect(
                    new URL('/pdf-' + redirects++, url).href,
                )
            const head = request.headers.get('range') === 'bytes=0-65535'
            return new Response(head ? new Uint8Array(65536) : 'new', {
                status: 206,
                headers: {
                    ETag: '"v1"',
                    'Content-Range': head
                        ? 'bytes 0-65535/65539'
                        : 'bytes 65536-65538/65539',
                },
            })
        },
    })
    await expect(
        snapshot(new URL('/invoice.pdf', server.url), undefined, undefined, {
            onRanges: mock(() => {}),
        }),
    ).rejects.toThrow('inconsistent byte range')
    expect(redirects).toBe(2)
})

test('joins short ranges into a complete file and validates every response length', async () => {
    const length = 65539
    function head() {
        return new Response(new Uint8Array(65536), {
            status: 206,
            headers: {
                ETag: '"same"',
                'Content-Range': `bytes 0-65535/${length}`,
            },
        })
    }
    function tail(bytes: string) {
        return new Response(bytes, {
            status: 206,
            headers: {
                ETag: '"same"',
                'Content-Range': `bytes 65536-65538/${length}`,
            },
        })
    }
    spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(head())
        .mockResolvedValueOnce(tail('abc'))
        .mockResolvedValueOnce(head())
        .mockResolvedValueOnce(tail('ab'))
    const onRanges = mock(() => {})
    function open() {
        return snapshot(endpoint, undefined, undefined, { onRanges })
    }
    const input = await open()
    expect('pdf' in input && input.pdf.size).toBe(length)
    expect(onRanges).not.toHaveBeenCalled()
    await expect(open()).rejects.toThrow('Incomplete PDF range')
})

test('falls back to a simple GET when a Range preflight rejects with TypeError', async () => {
    const fetchPdf = spyOn(globalThis, 'fetch')
        .mockRejectedValueOnce(new TypeError('Failed to fetch'))
        .mockResolvedValueOnce(
            new Response('whole', { headers: { 'Content-Length': '5' } }),
        )
    const onRanges = mock(() => {})
    const input = await snapshot(endpoint, undefined, undefined, { onRanges })
    expect('pdf' in input && (await input.pdf.text())).toBe('whole')
    expect(fetchPdf).toHaveBeenCalledTimes(2)
    expect(fetchPdf.mock.calls[0]?.[1]?.headers).toEqual({
        Range: 'bytes=0-65535',
    })
    expect(fetchPdf.mock.calls[1]?.[1]?.headers).toBeUndefined()
    expect(onRanges).not.toHaveBeenCalled()
})

function xrefRow(off: number) {
    return `${String(off).padStart(10, '0')} 00000 n \n`
}

test('opens large ranged PDFs from head and tail only, then fetches distant objects on demand', async () => {
    const encoder = new TextEncoder()
    const header = '%PDF-1.4\n'
    const obj1 = '1 0 obj\n<< /Type /Catalog >>\nendobj\n'
    const obj2 = '2 0 obj\n%' + 'a'.repeat(520 * 1024) + '\nendobj\n'
    const obj3 = '3 0 obj\n<< /Length 0 >>\nendobj\n'
    const obj4 = '4 0 obj\n%' + 'b'.repeat(700 * 1024) + '\nendobj\n'
    const offset1 = header.length
    const offset2 = offset1 + obj1.length
    const offset3 = offset2 + obj2.length
    const offset4 = offset3 + obj3.length
    const xrefOffset = offset4 + obj4.length
    const trailer =
        'xref\n0 5\n0000000000 65535 f \n' +
        xrefRow(offset1) +
        xrefRow(offset2) +
        xrefRow(offset3) +
        xrefRow(offset4) +
        `trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n${xrefOffset}\n%%EOF\n`
    const full = encoder.encode(header + obj1 + obj2 + obj3 + obj4 + trailer)
    let transferred = 0
    spyOn(globalThis, 'fetch').mockImplementation(
        Object.assign(
            async (_url: string | URL | Request, init?: RequestInit) => {
                const range = (
                    init?.headers as Record<string, string> | undefined
                )?.Range
                const match = /^bytes=(\d+)-(\d+)$/.exec(range ?? '')
                if (!match) throw new Error(`Unexpected range header: ${range}`)
                const start = Number(match[1])
                const end = Math.min(Number(match[2]), full.length - 1)
                transferred += end - start + 1
                return new Response(full.subarray(start, end + 1), {
                    status: 206,
                    headers: {
                        ETag: '"v1"',
                        'Content-Range': `bytes ${start}-${end}/${full.length}`,
                    },
                })
            },
            { preconnect: fetch.preconnect },
        ),
    )

    let activeRanges: PdfRanges | undefined
    const onRanges = mock((ranges: PdfRanges) => {
        activeRanges = ranges
    })
    const input = await snapshot(endpoint, undefined, undefined, { onRanges })
    expect('pdf' in input).toBe(true)
    const opened = 64 * 1024 + Math.ceil(full.length / 32)
    expect(transferred).toBe(opened)
    expect(onRanges).toHaveBeenCalledTimes(1)
    expect(activeRanges!.complete).toBe(false)

    // Loading a distant object fetches only its block, not the whole file.
    await activeRanges!.load(3, undefined)
    expect(transferred).toBe(opened + 256 * 1024)
    expect(activeRanges!.complete).toBe(false)

    // Re-requesting an already-loaded object escalates to complete the file.
    const completed = await activeRanges!.load(1, undefined)
    expect(activeRanges!.complete).toBe(true)
    expect(transferred).toBe(full.length)
    expect(completed.size).toBe(full.length)
})

function startsWithMarkup(head: Uint8Array) {
    return head[0] === '<'.charCodeAt(0)
}

/** A fetch that streams `text` in two chunks once it is read. */
function streamed(steps: string[], text: string) {
    return Object.assign(
        async () => {
            steps.push('fetch')
            return new Response(
                new ReadableStream<Uint8Array>(
                    {
                        pull(controller) {
                            steps.push('read')
                            // A short first chunk does not decide yet.
                            const bytes = new TextEncoder().encode(text)
                            controller.enqueue(bytes.subarray(0, 2))
                            controller.enqueue(bytes.subarray(2))
                            controller.close()
                        },
                    },
                    { highWaterMark: 0 },
                ),
            )
        },
        { preconnect: fetch.preconnect },
    )
}

describe('a source that may hold XML', () => {
    const xml = '<?xml version="1.0"?><Invoice/>'

    test('comes back as XML from bytes, Blobs and Files', async () => {
        const file = new File([xml], 'invoice.pdf', { type: 'application/pdf' })
        const prepare = mock(() => {})
        const sources = await Promise.all(
            [
                new TextEncoder().encode(xml),
                new TextEncoder().encode(xml).buffer,
                new Blob([xml]),
                file,
            ].map((source) =>
                snapshot(source, undefined, prepare, {}, startsWithMarkup),
            ),
        )
        expect(
            await Promise.all(
                sources.map((source) => 'xml' in source && source.xml.text()),
            ),
        ).toEqual([xml, xml, xml, xml])
        // A File stays itself, with its name.
        expect('xml' in sources[3]! && sources[3].xml).toBe(file)
        expect(prepare).not.toHaveBeenCalled()

        const pdf = await snapshot(
            new Blob(['%PDF-1.7']),
            undefined,
            prepare,
            {},
            startsWithMarkup,
        )
        expect('pdf' in pdf && (await pdf.pdf.text())).toBe('%PDF-1.7')
    })

    test('starts the engine for a URL once its first bytes show a PDF', async () => {
        const steps: string[] = []
        spyOn(globalThis, 'fetch')
            .mockImplementationOnce(streamed(steps, xml))
            .mockImplementationOnce(streamed(steps, '%PDF-1.7'))
            .mockImplementationOnce(streamed(steps, '%PDF-1.7'))
        const prepare = mock(() => void steps.push('prepare'))
        const isXml = mock(startsWithMarkup)
        // Neither path names a PDF; the query does not count.
        const api = 'https://files.example.test/api/invoices/7'
        const source = await snapshot(api, undefined, prepare, {}, isXml)
        expect('xml' in source && (await source.xml.text())).toBe(xml)
        expect(steps).toEqual(['fetch', 'read'])
        // The test saw the whole file, which is shorter than its head.
        expect(isXml.mock.calls[0]?.[0].length).toBe(xml.length)

        steps.length = 0
        const pdf = await snapshot(
            `${api}?name=invoice.pdf`,
            undefined,
            prepare,
            {},
            isXml,
        )
        expect('pdf' in pdf && (await pdf.pdf.text())).toBe('%PDF-1.7')
        expect(steps).toEqual(['fetch', 'read', 'prepare'])

        // Without the test, the engine starts while the file downloads.
        steps.length = 0
        await snapshot(api, undefined, prepare)
        expect(steps).toEqual(['prepare', 'fetch', 'read'])
    })

    test('starts the engine at once for a path that names a PDF', async () => {
        const steps: string[] = []
        spyOn(globalThis, 'fetch')
            .mockImplementationOnce(streamed(steps, '%PDF-1.7'))
            .mockImplementationOnce(streamed(steps, xml))
        const prepare = mock(() => void steps.push('prepare'))
        const pdf = await snapshot(
            'https://files.example.test/scans/Invoice.PDF#page=2',
            undefined,
            prepare,
            {},
            startsWithMarkup,
        )
        expect('pdf' in pdf && (await pdf.pdf.text())).toBe('%PDF-1.7')
        expect(steps).toEqual(['prepare', 'fetch', 'read'])

        // The first bytes still decide what the file is.
        steps.length = 0
        const source = await snapshot(
            endpoint,
            undefined,
            prepare,
            {},
            startsWithMarkup,
        )
        expect('xml' in source && (await source.xml.text())).toBe(xml)
        expect(steps).toEqual(['prepare', 'fetch', 'read'])
    })

    test('reads all of a large XML file that the first range only begins', async () => {
        const large = `<Invoice>${'x'.repeat(300_000)}</Invoice>`
        const fetchXml = spyOn(globalThis, 'fetch')
            .mockResolvedValueOnce(
                new Response(large.slice(0, 65_536), {
                    status: 206,
                    headers: {
                        'Content-Range': `bytes 0-65535/${large.length}`,
                        ETag: '"one"',
                    },
                }),
            )
            .mockResolvedValueOnce(new Response(large))
        const onRanges = mock(() => {})
        const onProgress = mock(() => {})
        const source = await snapshot(
            endpoint,
            undefined,
            undefined,
            { onRanges, onProgress },
            startsWithMarkup,
        )
        expect('xml' in source && (await source.xml.text())).toBe(large)
        expect(fetchXml).toHaveBeenCalledTimes(2)
        expect(fetchXml.mock.calls[1]?.[1]?.headers).toBeUndefined()
        expect(onRanges).not.toHaveBeenCalled()
        expect(onProgress).toHaveBeenLastCalledWith({
            loaded: large.length,
            total: large.length,
        })
    })

    test('returns a small XML file from the first range', async () => {
        const fetchXml = spyOn(globalThis, 'fetch').mockResolvedValueOnce(
            new Response(xml, {
                status: 206,
                headers: {
                    'Content-Range': `bytes 0-${xml.length - 1}/${xml.length}`,
                },
            }),
        )
        const source = await snapshot(
            endpoint,
            undefined,
            undefined,
            { onRanges: mock(() => {}) },
            startsWithMarkup,
        )
        expect('xml' in source && (await source.xml.text())).toBe(xml)
        expect(fetchXml).toHaveBeenCalledTimes(1)
    })
})
