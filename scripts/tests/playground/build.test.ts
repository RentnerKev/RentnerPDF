// The playground build (`bun run playground:build`) and its local server:
// the browser bundle of @rentnerkev/pdf and the render worker must load the
// WebAssembly engine and the default fonts from next to themselves, the app
// and the editor's documents must share one instance of the package, every
// URL must be relative (static hosting below any path), the development
// server's code must stay out of static builds, and the server must serve
// the files with the right types.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { readdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { pathToFileURL } from 'node:url'
import { buildPlayground } from '../../playground/build.ts'
import { servePlayground } from '../../playground/serve.ts'
import { createWorkerEngine } from '../../../web/src/index.ts'
import { pdfText } from '../../../web/src/tests/fixtures.ts'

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

function url(path: string): string {
    return `http://127.0.0.1:${server.port}${path}`
}

/** The text of every script in a build's `lib/`. */
async function scriptsOf(dir: string): Promise<string[]> {
    const lib = join(dir, 'lib')
    const names = (await readdir(lib)).filter((file) => file.endsWith('.js'))
    return Promise.all(names.map((file) => Bun.file(join(lib, file)).text()))
}

/** Whether a build's scripts listen to the development server's events. */
function events(code: readonly string[]): boolean {
    return code.some((text) => text.includes('/api/events'))
}

describe('buildPlayground', () => {
    test('writes the app, the library, its engine, fonts and examples', () => {
        for (const file of [
            'index.html',
            'app.css',
            'lib/main.js',
            'lib/render-worker.js',
            'lib/index.js',
            'lib/jsx-runtime.js',
            'lib/jsx-dev-runtime.js',
            'lib/pkg/rentnerpdf_wasm.js',
            'lib/pkg/rentnerpdf_wasm_bg.wasm',
            'wasm/pkg/rentnerpdf_browser.wasm',
            'wasm/pkg/rentnerpdf_dictionary_thai.bin',
            'wasm/pkg/rentnerpdf_dictionary_lao.bin',
            'wasm/pkg/rentnerpdf_dictionary_khmer.bin',
            'wasm/pkg/rentnerpdf_dictionary_myanmar.bin',
            'wasm/pkg/rentnerpdf_viewer.js',
            'wasm/pkg/rentnerpdf_viewer.wasm',
            'wasm/pkg/rentnerpdf_viewer_layout.wasm',
            'wasm/pkg/rentnerpdf_viewer_images.wasm',
            'wasm/pkg/rentnerpdf_viewer_security.wasm',
            'wasm/pkg/rentnerpdf_viewer_writer.wasm',
            'wasm/pkg/rentnerpdf_invoice.wasm',
            'fonts/NotoSans-Regular.ttf',
            'fonts/OFL.txt',
            'fonts/FoxitSans.pfb',
            'examples/invoice.tsx',
            'examples/report.tsx',
            'examples/form.tsx',
            'examples/data-table.tsx',
            'examples/factories.ts',
        ]) {
            expect(files).toContain(file)
        }
    })

    test('the app and the import map entries share one @rentnerkev/pdf', async () => {
        const lib = join(outDir, 'lib')
        const scripts = (await readdir(lib)).filter((file) =>
            file.endsWith('.js'),
        )
        const withElements: string[] = []
        for (const file of scripts) {
            // eslint-disable-next-line no-await-in-loop -- a few small files
            const code = await Bun.file(join(lib, file)).text()
            if (code.includes('rentnerpdf.element')) withElements.push(file)
        }
        // One shared chunk defines the elements; no entry has its own copy.
        expect(withElements).toHaveLength(1)
        expect(withElements[0]).toStartWith('chunk-')
        const page = await Bun.file(join(outDir, 'index.html')).text()
        expect(page).toContain('src="./lib/main.js"')
        expect(page).toContain('"@rentnerkev/pdf": "./lib/index.js"')
        expect(page).toContain(
            '"@rentnerkev/pdf/jsx-dev-runtime": "./lib/jsx-dev-runtime.js"',
        )
        expect(page).not.toMatch(/(?:src|href)="\//)
    })

    test('static builds do not connect to a development server', async () => {
        expect(events(await scriptsOf(outDir))).toBe(false)
        const devDir = join(base, 'dev')
        await buildPlayground({ outDir: devDir, dev: true })
        expect(events(await scriptsOf(devDir))).toBe(true)
    })

    test('the editor and the transpiler load in their own chunks', async () => {
        const main = await Bun.file(join(outDir, 'lib/main.js')).text()
        // A class of CodeMirror's DOM and an option only Sucrase knows.
        expect(main).not.toContain('cm-content')
        expect(main).not.toContain('enableLegacyTypeScriptModuleInterop')
    })

    test('the built render worker renders with the engine next to it', async () => {
        const worker = new Worker(
            pathToFileURL(join(outDir, 'lib/render-worker.js')).href,
        )
        const engine = await createWorkerEngine({ worker })
        try {
            const result = await engine.renderDetailed({
                pages: [{ children: [{ t: 'text', text: 'From the worker' }] }],
            })
            expect(engine.backend).toBe('wasm')
            expect(result.pageCount).toBe(1)
            expect(pdfText(result.pdf)).toStartWith('%PDF-')
        } finally {
            await engine.close()
        }
    })

    test('the browser bundle renders with the WebAssembly engine next to it', async () => {
        const library = (await import(
            pathToFileURL(join(outDir, 'lib/index.js')).href
        )) as typeof import('../../../web/src/index.ts')
        const engine = await library.createEngine({ backend: 'wasm' })
        const pdf = await engine.render(
            library.document({ title: 'Bundle' }, [
                library.page({ size: 'A5' }, [library.text('Hello')]),
            ]),
        )
        expect(engine.backend).toBe('wasm')
        expect(pdfText(pdf)).toStartWith('%PDF-')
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
})
