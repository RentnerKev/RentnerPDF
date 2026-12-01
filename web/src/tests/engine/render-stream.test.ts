// `Engine.renderToStream`: the PDF in chunks, errors and cancellation.
import { describe, expect, test } from 'bun:test'
import { createEngine, RentnerPdfError } from '../../index.ts'
import {
    brokenDocument,
    eventually,
    labelDocument,
    longDocument,
} from './batch-documents.ts'

const readAll = async (
    stream: ReadableStream<Uint8Array>,
): Promise<{ bytes: Uint8Array; chunks: number }> => {
    const parts: Uint8Array[] = []
    for await (const chunk of stream) parts.push(chunk)
    return { bytes: Buffer.concat(parts), chunks: parts.length }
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
        expect(new TextDecoder('latin1').decode(pdf.subarray(0, 5))).toBe(
            '%PDF-',
        )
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
