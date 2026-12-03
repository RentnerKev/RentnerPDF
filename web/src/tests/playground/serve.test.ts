import { afterAll, beforeAll, expect, test } from 'bun:test'
import { mkdtemp, rmdir, unlink, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { servePlayground } from '../../../../scripts/playground/serve.ts'

let directory: string
let server: ReturnType<typeof servePlayground>

beforeAll(async () => {
    directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-playground-server-'))
    await writeFile(join(directory, 'index.html'), '<p>Playground</p>')
    server = servePlayground({ dir: directory, port: 0 })
})

afterAll(async () => {
    await server?.stop(true)
    if (directory !== undefined) {
        await unlink(join(directory, 'index.html'))
        await rmdir(directory)
    }
})

const url = (path: string): string => `http://127.0.0.1:${server.port}${path}`

test('serves the local page and accepts plain UTF-8 editor source', async () => {
    const page = await fetch(url('/'))
    expect(page.status).toBe(200)
    expect(await page.text()).toBe('<p>Playground</p>')

    const result = await fetch(url('/api/transpile'), {
        method: 'POST',
        headers: {
            'content-type': 'text/plain; charset=utf-8',
            origin: new URL(url('/')).origin,
        },
        body: 'export default <Document title="Grüße" />',
    })
    expect(result.status).toBe(200)
    expect(await result.json()).toMatchObject({
        ok: true,
        code: expect.stringContaining('@rentnerkev/pdf/jsx-runtime'),
    })
})

const send = (body: string | Uint8Array<ArrayBuffer>, type: string) =>
    fetch(url('/api/transpile'), {
        method: 'POST',
        headers: { 'content-type': type },
        body,
    })

test('validates media type, UTF-8 encoding and request length', async () => {
    const json = await send('{}', 'application/json')
    expect(json.status).toBe(415)
    await json.text()
    const invalidUtf8 = await send(Uint8Array.of(0xff), 'text/plain')
    expect(invalidUtf8.status).toBe(400)
    await invalidUtf8.text()
    const oversized = await send(
        ' '.repeat(1024 * 1024 + 1),
        'text/plain',
    ).catch((error: unknown) => error)
    if (oversized instanceof Response) {
        expect(oversized.status).toBe(413)
        await oversized.text()
    } else {
        // Bun can end the connection at the transport cap before fetch runs.
        expect(oversized).toMatchObject({ code: 'ECONNRESET' })
    }
})

test('counts bytes when the editor source arrives in chunks', async () => {
    const encoder = new TextEncoder()
    const source = encoder.encode('export default "Grüße"')
    const split = source.indexOf(0xc3) + 1
    const chunks = new ReadableStream<Uint8Array>({
        start(controller) {
            controller.enqueue(source.subarray(0, split))
            controller.enqueue(source.subarray(split))
            controller.close()
        },
    })
    const response = await fetch(url('/api/transpile'), {
        method: 'POST',
        headers: { 'content-type': 'text/plain' },
        body: chunks,
    })
    expect(response.status).toBe(200)
    expect(await response.json()).toMatchObject({ ok: true })
})

test('returns HTTP 413 when the streamed body exceeds the source limit', async () => {
    const target = new URL(url('/api/transpile'))
    const chunks = new ReadableStream<Uint8Array>({
        start(controller) {
            controller.enqueue(new Uint8Array(1024 * 1024))
            controller.enqueue(Uint8Array.of(32))
            controller.close()
        },
    })
    const response = await server.fetch(
        new Request(target.href, {
            method: 'POST',
            headers: { 'content-type': 'text/plain', host: target.host },
            body: chunks,
        }),
    )
    expect(response.status).toBe(413)
    expect(await response.json()).toMatchObject({
        error: 'The source is larger than 1 MiB.',
    })
})
