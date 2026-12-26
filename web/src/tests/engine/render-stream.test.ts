// `Engine.renderToStream`: the PDF in chunks, errors, cancellation and HTTP
// responses.
import { describe, expect, test } from 'bun:test'
import { createServer } from 'node:http'
import { Readable } from 'node:stream'
import { pipeline } from 'node:stream/promises'
import {
    createEngine,
    type DocumentInput,
    type Engine,
    RentnerPdfError,
    type RenderProgress,
} from '../../index.ts'
import { pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'
import {
    brokenDocument,
    eventually,
    labelDocument,
    longDocument,
} from './batch-documents.ts'

async function readAll(
    stream: ReadableStream<Uint8Array>,
): Promise<{ bytes: Uint8Array; chunks: number }> {
    const parts: Uint8Array[] = []
    for await (const chunk of stream) parts.push(chunk)
    return { bytes: Buffer.concat(parts), chunks: parts.length }
}

interface PdfServer extends AsyncDisposable {
    readonly url: string
    /** How sending each response ended: `undefined`, or why it failed. */
    readonly sent: Promise<unknown>[]
}

/** A server that answers every request with the stream of `document`. */
async function pdfServer(
    engine: Engine,
    document: DocumentInput,
    onProgress?: (progress: RenderProgress) => void,
): Promise<PdfServer> {
    const sent: Promise<unknown>[] = []
    const server = createServer((_request, response) => {
        response.setHeader('content-type', 'application/pdf')
        const stream = engine.renderToStream(
            document,
            onProgress && { onProgress },
        )
        sent.push(settle(pipeline(Readable.fromWeb(stream), response)))
    })
    await new Promise<void>((resolve) => {
        server.listen(0, '127.0.0.1', resolve)
    })
    const address = server.address()
    if (address === null || typeof address === 'string') {
        throw new Error('the server has no port')
    }
    return {
        url: `http://127.0.0.1:${address.port}/`,
        sent,
        [Symbol.asyncDispose]: async () => {
            const closed = new Promise((resolve) => {
                server.close(resolve)
            })
            server.closeAllConnections()
            await closed
        },
    }
}

describe('renderToStream', () => {
    test('streams the bytes render() returns, in chunks', async () => {
        const engine = await createEngine()
        const document = longDocument(6000)
        const expected = await engine.render(document)
        const { bytes, chunks } = await readAll(engine.renderToStream(document))
        expect(Buffer.compare(bytes, expected)).toBe(0)
        expect(chunks).toBe(Math.ceil(expected.length / (64 * 1024)))
        expect(chunks).toBeGreaterThan(1)
    })

    test('works as the body of a Response', async () => {
        const engine = await createEngine()
        const response = new Response(
            engine.renderToStream(labelDocument('Response')),
            { headers: { 'content-type': 'application/pdf' } },
        )
        const pdf = new Uint8Array(await response.arrayBuffer())
        expect(pdfText(pdf)).toStartWith('%PDF-')
    })

    test.each(['native', 'wasm'] as const)(
        'every chunk of the %s engine has a buffer of its own',
        async (backend) => {
            const engine = await createEngine({ backend })
            const document = longDocument(6000)
            const expected = await engine.render(document)
            const parts: Uint8Array[] = []
            for await (const chunk of engine.renderToStream(document)) {
                expect(chunk.buffer.byteLength).toBe(chunk.length)
                // As for a worker: the chunk is gone here, the others are not.
                parts.push(structuredClone(chunk, { transfer: [chunk.buffer] }))
                expect(chunk.length).toBe(0)
            }
            expect(parts.length).toBeGreaterThan(1)
            expect(Buffer.compare(Buffer.concat(parts), expected)).toBe(0)
        },
    )

    test('sends the PDF through HTTP', async () => {
        const engine = await createEngine()
        const document = longDocument(6000)
        const expected = await engine.render(document)
        await using server = await pdfServer(engine, document)
        const response = await fetch(server.url)
        expect(response.status).toBe(200)
        expect(response.headers.get('content-type')).toBe('application/pdf')
        expect(Buffer.compare(await response.bytes(), expected)).toBe(0)
        expect(await server.sent[0]).toBeUndefined()
    })

    test('a client that leaves cancels the render', async () => {
        const engine = await createEngine()
        const stages: string[] = []
        await using server = await pdfServer(
            engine,
            longDocument(60_000),
            ({ stage }) => stages.push(stage),
        )
        const client = new AbortController()
        const response = settle(fetch(server.url, { signal: client.signal }))
        expect(
            await eventually(() => engine.stats().rendersActive > 0, 5000),
        ).toBe(true)
        client.abort()
        expect(await response).toMatchObject({ name: 'AbortError' })
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 5000),
        ).toBe(true)
        expect(await server.sent[0]).toBeInstanceOf(Error)
        expect(stages).not.toContain('done')
    })

    test('a failed render ends the connection', async () => {
        const engine = await createEngine()
        await using server = await pdfServer(engine, brokenDocument())
        const read = fetch(server.url).then((response) => response.bytes())
        expect(await settle(read)).toBeInstanceOf(Error)
        expect(await server.sent[0]).toMatchObject({
            code: 'UNSUPPORTED_IMAGE',
        })
    })

    test('errors with the render error', async () => {
        const engine = await createEngine()
        const error = await readAll(
            engine.renderToStream(brokenDocument()),
        ).then(
            () => undefined,
            (caught: unknown) => caught,
        )
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({ code: 'UNSUPPORTED_IMAGE' })
        // A stream nobody reads does not leave an unhandled rejection.
        engine.renderToStream(brokenDocument())
        await new Promise((resolve) => setTimeout(resolve, 20))
        // A closed engine fails the stream, not the call.
        await engine.close()
        const closed = engine.renderToStream(labelDocument('closed'))
        expect(await settle(readAll(closed))).toMatchObject({
            code: 'ENGINE_CLOSED',
        })
    })

    test('a signal and cancelling the stream cancel the render', async () => {
        const engine = await createEngine({ threads: 2 })
        const reason = new Error('client went away')
        const error = await readAll(
            engine.renderToStream(longDocument(8000), {
                signal: AbortSignal.abort(reason),
            }),
        ).then(
            () => undefined,
            (caught: unknown) => caught,
        )
        expect(error).toMatchObject({ code: 'ABORTED', cause: reason })

        const stream = engine.renderToStream(longDocument(8000))
        await eventually(() => engine.stats().rendersActive > 0, 2000)
        await stream.cancel(new Error('not needed'))
        expect(
            await eventually(() => engine.stats().rendersActive === 0, 2000),
        ).toBe(true)
    })
})
