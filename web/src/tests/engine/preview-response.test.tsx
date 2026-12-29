// `previewResponse()` of the root and the React entry: the answers to what
// `<PdfPreview render="/api/…">` posts, invalid bodies and clients that leave.
import { afterAll, beforeAll, describe, expect, spyOn, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    Page,
    type PreviewHttpRequest,
    previewResponse,
    type PreviewResponseOptions,
    renderPreview,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { PreviewCache } from '../../preview/cache.ts'
import {
    knownContent,
    pagesRequest,
    pdfRequest,
} from '../../preview/request.ts'
import { previewResponse as reactPreviewResponse } from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'
import { longDocument } from './batch-documents.ts'

const url = 'http://localhost/api/invoice-preview'
const maxBytes = 4 * 1024 * 1024

const engines: { engine?: Engine } = {}
beforeAll(async () => {
    engines.engine = await createEngine()
})
afterAll(async () => {
    await engines.engine?.close()
})

/** The JSON that a preview posts. */
function post(body: unknown, signal?: AbortSignal): Request {
    return new Request(url, {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: typeof body === 'string' ? body : JSON.stringify(body),
        ...(signal && { signal }),
    })
}

function invoice(input: unknown) {
    return (
        <Document>
            <Page size="A6">
                <Text>{`Invoice ${JSON.stringify(input)}`}</Text>
            </Page>
        </Document>
    )
}

type OwnDocument = ReturnType<typeof invoice>

type Respond = (
    request: PreviewHttpRequest,
    document?: (
        input: unknown,
    ) => OwnDocument | Response | Promise<OwnDocument | Response>,
    options?: PreviewResponseOptions,
) => Promise<Response>

const entries: [string, Respond][] = [
    [
        '@rentnerkev/pdf',
        (request, document = invoice, options = engines) =>
            previewResponse(request, document, options),
    ],
    [
        '@rentnerkev/pdf/react',
        (request, document = invoice, options = engines) =>
            reactPreviewResponse(
                request,
                async (input) => {
                    const made = await document(input)
                    return made instanceof Response ? made : toReact(made)
                },
                options,
            ),
    ],
]

describe.each(entries)('previewResponse() of %s', (_entry, respond) => {
    test('answers with the preview of the input', async () => {
        const input = { number: 'RE-1001', items: [1, null, 'Müller 🧾'] }
        const response = await respond(post({ input, request: '' }))
        expect(response.status).toBe(200)
        expect(Object.fromEntries(response.headers)).toEqual({
            'cache-control': 'no-store',
            'content-type': 'application/octet-stream',
        })
        const expected = await engines.engine!.renderPreview(invoice(input))
        expect(same(await response.bytes(), expected)).toBe(true)
    })

    test('uses the default engine without one', async () => {
        const response = await respond(
            post({ input: 1, request: '' }),
            invoice,
            {},
        )
        expect(
            same(await response.bytes(), await renderPreview(invoice(1))),
        ).toBe(true)
    })

    test('passes on what the preview asks for', async () => {
        const pdf = await respond(post({ input: 1, request: pdfRequest() }))
        expect(await pdf.text()).toStartWith('%PDF-')
        const nothing = knownContent(new PreviewCache(), [])
        const request = pagesRequest({ first: 0, count: 1 }, 1, nothing)
        const pages = await respond(post({ input: 1, request }))
        expect(await pages.text()).toStartWith('RPDL')
    })

    test('waits for the document', async () => {
        const response = await respond(
            post({ input: 'A', request: '' }),
            async (input) => {
                await Bun.sleep(1)
                return invoice(input)
            },
        )
        const expected = await engines.engine!.renderPreview(invoice('A'))
        expect(same(await response.bytes(), expected)).toBe(true)
    })

    test.each([
        ['a response', () => new Response('Invalid', { status: 422 })],
        [
            'the promise of one',
            () => Promise.resolve(new Response('Invalid', { status: 422 })),
        ],
    ])('answers with %s of the application', async (_name, document) => {
        const response = await respond(
            post({ input: 1, request: '' }),
            document,
            { ...engines, headers: { 'x-own': 'yes' } },
        )
        expect(response.status).toBe(422)
        expect(response.headers.has('x-own')).toBe(false)
        expect(await response.text()).toBe('Invalid')
    })

    test.each([
        ['a preview', { input: 1, request: '' }],
        ['a refused body', {}],
    ])('takes own headers for %s, which win', async (_name, body) => {
        const { headers } = await respond(post(body), invoice, {
            ...engines,
            headers: {
                'Access-Control-Allow-Origin': 'https://example.com',
                'Cache-Control': 'private',
            },
        })
        expect(headers.get('cache-control')).toBe('private')
        expect(headers.get('access-control-allow-origin')).toBe(
            'https://example.com',
        )
    })

    test.each([
        ['no body', new Request(url, { method: 'POST' })],
        ['an empty body', post('')],
        ['broken JSON', post('{"input": 1, "request": ""')],
        ['JSON without fields', post('null')],
        ['a list', post([])],
        ['no input', post({ draft: 1, request: '' })],
        ['no request', post({ input: 1 })],
        ['another request', post({ input: 1, request: 1 })],
        ['a malformed request', post({ input: 1, request: 'AwAA!' })],
        ['a cut request', post({ input: 1, request: 'AwAA' })],
        ['a long request', post({ input: 1, request: 'A'.repeat(400_000) })],
        [
            'invalid UTF-8',
            new Request(url, {
                method: 'POST',
                body: Buffer.from('{"input":"\xff","request":""}', 'latin1'),
            }),
        ],
    ])('refuses %s', async (_name, request) => {
        const response = await respond(request.clone())
        expect(response.status).toBe(400)
        expect(Object.fromEntries(response.headers)).toEqual({
            'cache-control': 'no-store',
            'content-type': 'text/plain; charset=utf-8',
        })
        expect(await response.text()).toStartWith(
            'The body is not a request of <PdfPreview>',
        )
    })

    test('reads no more than 4 MiB', async () => {
        const frame = JSON.stringify({ input: '', request: '' }).length
        function sized(bytes: number): string {
            return JSON.stringify({
                input: 'x'.repeat(bytes - frame),
                request: '',
            })
        }
        let calls = 0
        function count() {
            calls++
            return new Response('read')
        }
        const largest = await respond(post(sized(maxBytes)), count)
        expect(await largest.text()).toBe('read')
        const tooLarge = await respond(post(sized(maxBytes + 1)), count)
        expect(tooLarge.status).toBe(413)
        expect(tooLarge.headers.get('cache-control')).toBe('no-store')
        expect(await tooLarge.text()).toContain('larger than the 4 MiB')
        expect(calls).toBe(1)
    })

    test('stops to read a body without a length at the limit', async () => {
        let sent = 0
        let isCancelled = false
        const body = new ReadableStream<Uint8Array>({
            pull(controller) {
                sent += 64 * 1024
                controller.enqueue(new Uint8Array(64 * 1024).fill(32))
            },
            cancel() {
                isCancelled = true
            },
        })
        const response = await respond({
            body,
            headers: new Headers(),
            signal: new AbortController().signal,
        })
        expect(response.status).toBe(413)
        expect(isCancelled).toBe(true)
        expect(sent).toBeLessThan(maxBytes + 1024 * 1024)
    })

    test('stops to read a body when its client leaves', async () => {
        const client = new AbortController()
        const { promise: cancelled, resolve: cancel } =
            Promise.withResolvers<void>()
        const body = new ReadableStream<Uint8Array>({
            // The rest never arrives.
            start: (controller) => controller.enqueue(new Uint8Array(8)),
            cancel: () => cancel(),
        })
        const response = respond({
            body,
            headers: new Headers(),
            signal: client.signal,
        })
        await Bun.sleep(1)
        client.abort()
        expect((await response).status).toBe(499)
        await cancelled
    })

    test('is empty for a client that left', async () => {
        const early = await respond(
            post({ input: 1, request: '' }, AbortSignal.abort()),
        )
        expect(early.status).toBe(499)
        expect(early.body).toBeNull()

        const client = new AbortController()
        const late = await respond(
            post({ input: 1, request: '' }, client.signal),
            (input) => {
                client.abort()
                return invoice(input)
            },
        )
        expect(late.status).toBe(499)

        // The work of the application often ends with the same signal.
        const other = new AbortController()
        const failed = await respond(
            post({ input: 1, request: '' }, other.signal),
            () => {
                other.abort()
                throw new Error('The query was cancelled')
            },
        )
        expect(failed.status).toBe(499)
    })

    test('rejects when the document or its render fails', async () => {
        const failure = new Error('No such customer')
        const failures = await Promise.all(
            [
                () => {
                    throw failure
                },
                () => Promise.reject(failure),
            ].map((document) =>
                settle(respond(post({ input: 1, request: '' }), document)),
            ),
        )
        expect(failures).toEqual([failure, failure])

        const invalid = await settle(
            respond(post({ input: 1, request: '' }), () => (
                <Document>
                    <Page size={{ width: 'wide', height: '62mm' }} />
                </Document>
            )),
        )
        expect(invalid).toBeInstanceOf(RentnerPdfError)
        expect(invalid).toMatchObject({ code: 'INVALID_DOCUMENT' })
        const wrongTimeout = await settle(
            respond(post({ input: 1, request: '' }), invoice, {
                ...engines,
                timeoutMs: -1,
            }),
        )
        expect(wrongTimeout).toBeInstanceOf(RangeError)
    })
})

describe('a long render', () => {
    test('stops when it takes too long', async () => {
        const error = await settle(
            previewResponse(
                post({ input: 1, request: '' }),
                () => longDocument(60_000),
                { ...engines, timeoutMs: 1 },
            ),
        )
        expect(error).toMatchObject({
            code: 'ABORTED',
            message: expect.stringContaining('within 1 ms (timeoutMs)'),
        })
    })

    test('stops when the browser cancels, without an error', async () => {
        const errors: unknown[] = []
        const answers: number[] = []
        const log = spyOn(console, 'error').mockImplementation(
            (...values: unknown[]) => void errors.push(values),
        )
        const browser = new AbortController()
        const answered = Promise.withResolvers<void>()
        const server = Bun.serve({
            port: 0,
            async fetch(request) {
                try {
                    const response = await previewResponse(
                        request,
                        () => {
                            setTimeout(() => browser.abort(), 5)
                            return longDocument(200_000)
                        },
                        engines,
                    )
                    answers.push(response.status)
                    return response
                } catch (error) {
                    errors.push(error)
                    throw error
                } finally {
                    answered.resolve()
                }
            },
        })
        try {
            const cancelled = await settle(
                fetch(server.url, {
                    method: 'POST',
                    body: JSON.stringify({ input: 1, request: '' }),
                    signal: browser.signal,
                }),
            )
            expect(cancelled).toMatchObject({ name: 'AbortError' })
            await answered.promise
            expect(answers).toEqual([499])
            expect(errors).toEqual([])
        } finally {
            log.mockRestore()
            await server.stop(true)
        }
    })
})
