// The playground build (`bun run playground:build`) and its local server:
// the browser bundle of @rentnerkev/pdf must load its WebAssembly engine and
// the default fonts from next to itself, and the server must serve the
// files with the right types and transpile only for its own page.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { buildPlayground } from '../../../../scripts/playground/build.ts'
import { servePlayground } from '../../../../scripts/playground/serve.ts'

let base: string
let outDir: string
let files: string[]
let server: ReturnType<typeof servePlayground>

beforeAll(async () => {
    base = await mkdtemp(join(tmpdir(), 'rentnerpdf-playground-'))
    outDir = join(base, 'site')
    await writeFile(join(base, 'secret.txt'), 'outside the build')
    files = await buildPlayground({ outDir })
    server = servePlayground({ dir: outDir, port: 0 })
})

afterAll(async () => {
    await server?.stop(true)
    if (base !== undefined) await rm(base, { recursive: true, force: true })
})

const url = (path: string): string => `http://127.0.0.1:${server.port}${path}`

describe('buildPlayground', () => {
    test('writes the app, the library, its engine, fonts and examples', () => {
        for (const file of [
            'index.html',
            'app.js',
            'app.css',
            'lib/index.js',
            'lib/jsx-runtime.js',
            'lib/jsx-dev-runtime.js',
            'lib/pkg/rentnerpdf_wasm.js',
            'lib/pkg/rentnerpdf_wasm_bg.wasm',
            'fonts/NotoSans-Regular.ttf',
            'fonts/OFL.txt',
            'examples/invoice.tsx',
            'examples/report.tsx',
            'examples/data-table.tsx',
            'examples/factories.ts',
        ]) {
            expect(files).toContain(file)
        }
    })

    test('keeps @rentnerkev/pdf out of the app bundle', async () => {
        const app = await Bun.file(join(outDir, 'app.js')).text()
        expect(app).toContain('"@rentnerkev/pdf"')
        expect(app).not.toContain('rentnerpdf.element')
    })

    test('the browser bundle renders with the WebAssembly engine next to it', async () => {
        const library = (await import(
            pathToFileURL(join(outDir, 'lib/index.js')).href
        )) as typeof import('../../index.ts')
        const engine = await library.createEngine({ backend: 'wasm' })
        const pdf = await engine.render(
            library.document({ title: 'Bundle' }, [
                library.page({ size: 'A5' }, [library.text('Hello')]),
            ]),
        )
        expect(engine.backend).toBe('wasm')
        expect(new TextDecoder().decode(pdf.subarray(0, 5))).toBe('%PDF-')
    })
})

describe('servePlayground', () => {
    test('serves the page, scripts and the WebAssembly module', async () => {
        const page = await fetch(url('/'))
        expect(page.status).toBe(200)
        expect(page.headers.get('content-type')).toContain('text/html')
        expect(await page.text()).toContain('importmap')
        const wasm = await fetch(url('/lib/pkg/rentnerpdf_wasm_bg.wasm'))
        expect(wasm.headers.get('content-type')).toBe('application/wasm')
        await wasm.arrayBuffer()
        const example = await fetch(url('/examples/invoice.tsx'))
        expect(example.headers.get('content-type')).toContain('text/plain')
        await example.text()
    })

    test('serves nothing outside the build', async () => {
        const responses = await Promise.all(
            ['/..%2fsecret.txt', '/..%5csecret.txt', '/missing.js'].map(
                (path) => fetch(url(path)),
            ),
        )
        expect(responses.map((response) => response.status)).toEqual([
            404, 404, 404,
        ])
        await Promise.all(responses.map((response) => response.text()))
    })

    test('transpiles for its own page only', async () => {
        const body = 'export default <Document />'
        const own = await fetch(url('/api/transpile'), {
            method: 'POST',
            headers: { origin: `http://127.0.0.1:${server.port}` },
            body,
        })
        const result = (await own.json()) as { ok: boolean; code?: string }
        expect(result.ok).toBe(true)
        expect(result.code).toContain('@rentnerkev/pdf/jsx-runtime')
        const foreign = await fetch(url('/api/transpile'), {
            method: 'POST',
            headers: { origin: 'https://example.com' },
            body,
        })
        expect(foreign.status).toBe(403)
        await foreign.text()
    })
})
