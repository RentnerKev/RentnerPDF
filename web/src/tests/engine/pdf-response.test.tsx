// `pdfResponse()` of the root and the React entry: the headers, file names,
// the render of a request and clients that leave.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    Page,
    type PdfRequestOptions,
    pdfResponse,
    type PdfResponseOptions,
    render,
    renderDetailed,
    renderToStream,
    RentnerPdfError,
    Text,
} from '../../index.ts'
import { pdfResponse as reactPdfResponse } from '../../react.ts'
import { toReact } from '../react/own-to-react.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'
import { longDocument } from './batch-documents.ts'
import { decrypted } from './decrypted.ts'

const pdf = new TextEncoder().encode('%PDF-1.7 sample')
const url = 'http://localhost/invoice.pdf'

const engines: { engine?: Engine } = {}
beforeAll(async () => {
    engines.engine = await createEngine()
})
afterAll(async () => {
    await engines.engine?.close()
})

function invoice() {
    return (
        <Document>
            <Page size="A6">
                <Text>Invoice RE-1001</Text>
            </Page>
        </Document>
    )
}

function disposition(options?: PdfResponseOptions): string | null {
    return pdfResponse(pdf, options).headers.get('content-disposition')
}

describe('a finished PDF', () => {
    test('is shown in the browser by default', async () => {
        const response = pdfResponse(pdf)
        expect(response.status).toBe(200)
        expect([...response.headers]).toEqual([
            ['content-disposition', 'inline'],
            ['content-type', 'application/pdf'],
        ])
        expect(await response.bytes()).toEqual(pdf)
        expect(disposition({ filename: 'RE-1001.pdf' })).toBe(
            'inline; filename="RE-1001.pdf"',
        )
        expect(disposition({ filename: 'RE-1001.pdf', download: true })).toBe(
            'attachment; filename="RE-1001.pdf"',
        )
        expect(disposition({ download: true })).toBe('attachment')
    })

    test('comes as bytes, a buffer or a stream', async () => {
        const shared = new Uint8Array(new SharedArrayBuffer(pdf.length))
        shared.set(pdf)
        const bodies = [
            Buffer.from(pdf),
            pdf.slice().buffer,
            shared,
            new Blob([pdf]).stream(),
        ]
        const sent = await Promise.all(
            bodies.map((body) => pdfResponse(body).bytes()),
        )
        for (const bytes of sent) expect(same(bytes, pdf)).toBe(true)
    })

    test('has any text as its file name', () => {
        const filename = 'Rechnung für Müller & Söhne (50 %) ’26 🧾.pdf'
        const header = disposition({ filename })
        expect(header).toBe(
            'inline; filename="Rechnung f_r M_ller & S_hne (50 _) _26 _.pdf"; ' +
                "filename*=UTF-8''Rechnung%20f%C3%BCr%20M%C3%BCller%20%26%20S%C3%B6hne%20%2850%20%25%29%20%E2%80%9926%20%F0%9F%A7%BE.pdf",
        )
        const encoded = /filename\*=UTF-8''([^;]*)$/.exec(header ?? '')?.[1]
        expect(decodeURIComponent(encoded ?? '')).toBe(filename)
    })

    test.each([
        ['a"; filename="evil.exe', 'a_; filename=_evil.exe'],
        ['a\r\nset-cookie: b=c', 'a__set-cookie_ b=c'],
        ['../../etc/passwd', '.._.._etc_passwd'],
        ['C:\\temp\\a.pdf', 'C__temp_a.pdf'],
        ['\u0000\u007f\u0085.pdf', '___.pdf'],
        ['half \ud83d.pdf', 'half _.pdf'],
    ])('makes the name %j harmless', (filename, safe) => {
        const response = pdfResponse(pdf, { filename })
        expect([...response.headers.keys()]).toEqual([
            'content-disposition',
            'content-type',
        ])
        expect(response.headers.get('content-disposition')).toBe(
            `inline; filename="${safe}"`,
        )
    })

    test('shortens a long name before its extension', () => {
        const header = disposition({ filename: `${'日'.repeat(2_000)}.pdf` })
        // 196 bytes are left beside `.pdf`: 65 characters of three bytes.
        expect(decodeURIComponent(header!.split("''")[1]!)).toBe(
            `${'日'.repeat(65)}.pdf`,
        )
        const longest = `${'a'.repeat(196)}.pdf`
        expect(disposition({ filename: longest })).toBe(
            `inline; filename="${longest}"`,
        )
    })

    test('is not sent without the password that it should have', () => {
        // JavaScript and a variable of the other type reach this.
        const options: PdfRequestOptions = {
            encryption: { userPassword: 'secret' },
        }
        for (const respond of [pdfResponse, reactPdfResponse]) {
            expect(() => respond(pdf, options)).toThrow(
                'pdfResponse() cannot encrypt a finished PDF',
            )
            expect(respond(pdf, { encryption: undefined } as object).ok).toBe(
                true,
            )
        }
    })

    test('ignores an empty name', () => {
        expect(disposition({ filename: '' })).toBe('inline')
        expect(disposition({ filename: '  ', download: true })).toBe(
            'attachment',
        )
    })

    test('takes own headers, which win', () => {
        for (const headers of [
            { 'Cache-Control': 'no-store', 'Content-Type': 'text/plain' },
            [
                ['cache-control', 'no-store'],
                ['content-type', 'text/plain'],
            ] as [string, string][],
            new Headers({
                'cache-control': 'no-store',
                'content-type': 'text/plain',
            }),
        ]) {
            const response = pdfResponse(pdf, { filename: 'a.pdf', headers })
            expect(Object.fromEntries(response.headers)).toEqual({
                'cache-control': 'no-store',
                'content-disposition': 'inline; filename="a.pdf"',
                'content-type': 'text/plain',
            })
        }
        expect(
            disposition({
                filename: 'a.pdf',
                headers: { 'content-disposition': 'attachment' },
            }),
        ).toBe('attachment')
    })

    test('refuses what is neither a PDF nor a request', () => {
        for (const wrong of [
            Promise.resolve(pdf),
            '%PDF-1.7',
            undefined,
            null,
            {},
        ]) {
            for (const respond of [pdfResponse, reactPdfResponse]) {
                expect(() => respond(wrong as never)).toThrow(
                    'pdfResponse() takes a PDF',
                )
            }
        }
    })
})

type Respond = (
    request: Request,
    options?: PdfRequestOptions,
    document?: ReturnType<typeof invoice>,
) => Promise<Response>

const entries: [string, Respond][] = [
    [
        '@rentnerkev/pdf',
        (request, options, document = invoice()) =>
            pdfResponse(request, document, options),
    ],
    [
        '@rentnerkev/pdf/react',
        (request, options, document = invoice()) =>
            reactPdfResponse(request, toReact(document), options),
    ],
]

describe.each(entries)('the answer to a request: %s', (_entry, respond) => {
    test('is the rendered document', async () => {
        const engine = engines.engine!
        const response = await respond(new Request(url), {
            engine,
            filename: 'RE-1001.pdf',
            headers: { 'cache-control': 'no-store' },
            timeoutMs: 60_000,
        })
        expect(Object.fromEntries(response.headers)).toEqual({
            'cache-control': 'no-store',
            'content-disposition': 'inline; filename="RE-1001.pdf"',
            'content-type': 'application/pdf',
        })
        const expected = await engine.render(invoice())
        expect(same(await response.bytes(), expected)).toBe(true)
    })

    test('can be protected with a password', async () => {
        const response = await respond(new Request(url), {
            engine: engines.engine!,
            encryption: { userPassword: 'open' },
        })
        const protectedPdf = await response.bytes()
        expect(decrypted(protectedPdf, '')).toBeUndefined()
        expect(decrypted(protectedPdf, 'open')).toBeDefined()
    })

    test('uses the default engine without one', async () => {
        const response = await respond(new Request(url))
        expect(same(await response.bytes(), await render(invoice()))).toBe(true)
    })

    test('is empty for a client that left', async () => {
        const engine = engines.engine!
        const early = await respond(
            new Request(url, { signal: AbortSignal.abort() }),
            { engine },
        )
        expect(early.status).toBe(499)
        expect(early.body).toBeNull()

        const client = new AbortController()
        function Leaving() {
            client.abort()
            return <Text>Nobody reads this</Text>
        }
        const late = await respond(
            new Request(url, { signal: client.signal }),
            { engine },
            <Document>
                <Page>
                    <Leaving />
                </Page>
            </Document>,
        )
        expect(late.status).toBe(499)
    })

    test('rejects when the render fails', async () => {
        const engine = engines.engine!
        const failed = await settle(
            respond(
                new Request(url),
                { engine },
                <Document>
                    <Page size={{ width: 'wide', height: '62mm' }} />
                </Document>,
            ),
        )
        expect(failed).toBeInstanceOf(RentnerPdfError)
        expect(failed).toMatchObject({ code: 'INVALID_DOCUMENT' })
        const invalid = await settle(
            respond(new Request(url), { engine, timeoutMs: -1 }),
        )
        expect(invalid).toBeInstanceOf(RangeError)
    })
})

describe('a request', () => {
    test('stops a render that takes too long', async () => {
        const error = await settle(
            pdfResponse(new Request(url), longDocument(60_000), {
                engine: engines.engine!,
                timeoutMs: 1,
            }),
        )
        expect(error).toMatchObject({
            code: 'ABORTED',
            message: expect.stringContaining('within 1 ms (timeoutMs)'),
        })
    })

    test('stops the render when the client leaves', async () => {
        const engine = engines.engine!
        const client = new AbortController()
        const answer = pdfResponse(
            new Request(url, { signal: client.signal }),
            longDocument(60_000),
            { engine },
        )
        setTimeout(() => client.abort(), 5)
        expect((await answer).status).toBe(499)
    })
})

describe('the root functions', () => {
    test('renderDetailed() renders with the default engine', async () => {
        const result = await renderDetailed(invoice())
        expect(result.pageCount).toBe(1)
        expect(result.warnings).toEqual([])
        expect(same(result.pdf, await render(invoice()))).toBe(true)
    })

    test('renderToStream() streams with the default engine', async () => {
        const response = pdfResponse(renderToStream(invoice()), {
            filename: 'RE-1001.pdf',
        })
        expect(response.headers.get('content-type')).toBe('application/pdf')
        expect(same(await response.bytes(), await render(invoice()))).toBe(true)
    })

    test('renderToStream() passes on errors, aborts and progress', async () => {
        const aborted = await settle(
            new Response(
                renderToStream(invoice(), { signal: AbortSignal.abort() }),
            ).bytes(),
        )
        expect(aborted).toMatchObject({ code: 'ABORTED' })
        const stages: string[] = []
        await new Response(
            renderToStream(invoice(), {
                onProgress: ({ stage }) => stages.push(stage),
            }),
        ).bytes()
        expect(stages.at(-1)).toBe('done')
    })
})
