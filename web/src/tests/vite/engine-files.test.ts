import { describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { rentnerPdf } from '../../vite.ts'
import { packageRoot } from '../../vite/client-bundle.ts'
import type { RenderChunkContextLike } from '../../vite/Types/engine-files.types.ts'

const source = new URL('../../', import.meta.url)

/** The engine files with their size in the package. */
const engineFiles = [
    'fonts/NotoSans-Bold.ttf',
    'fonts/NotoSans-BoldItalic.ttf',
    'fonts/NotoSans-Italic.ttf',
    'fonts/NotoSans-Regular.ttf',
    'wasm/pkg/rentnerpdf_invoice.wasm',
    'wasm/pkg/rentnerpdf_wasm.js',
    'wasm/pkg/rentnerpdf_wasm_bg.wasm',
].map((path) => ({
    name: path.replace(/^.*\//, ''),
    path,
    bytes: readFileSync(new URL(path, source)).length,
}))

/** The plugin context of Rolldown: emitted files get names with a hash. */
function chunkContext(consumer?: 'client' | 'server') {
    const emitted: { name: string; bytes: number }[] = []
    const context: RenderChunkContextLike = {
        ...(consumer === undefined
            ? {}
            : { environment: { config: { consumer } } }),
        emitFile({ name, source: bytes }) {
            emitted.push({ name, bytes: bytes.length })
            return name
        },
        getFileName: (reference) => `assets/${reference}?hash`,
    }
    return { context, emitted }
}

/** What the plugin for worker bundles makes of a chunk. */
function renderInWorker(code: string, fileName = 'assets/pdf.worker.js') {
    const [plugin] = rentnerPdf().config().worker.plugins()
    const { context, emitted } = chunkContext('client')
    const rendered = plugin?.renderChunk.call(context, code, { fileName })
    return { rendered, emitted }
}

describe('engine files in a build', () => {
    test('are those that the package loads next to its modules', () => {
        // Every module with a URL that the package keeps from bundlers.
        const modules = readdirSync(source, {
            recursive: true,
            encoding: 'utf8',
        })
            .filter((path) => /^(?!tests|playground).*\.ts$/.test(path))
            .map((path) => readFileSync(new URL(path, source), 'utf8'))
            .filter((code) => /@vite-ignore \*\/ '\.\.?\/\w+\//.test(code))
        expect(modules).toHaveLength(3)

        const { rendered, emitted } = renderInWorker(modules.join('\n'))
        const sorted = emitted.toSorted((left, right) =>
            left.name < right.name ? -1 : 1,
        )
        expect(sorted).toEqual(
            engineFiles.map(({ name, bytes }) => ({ name, bytes })),
        )
        for (const { name, path } of engineFiles) {
            expect(rendered?.code).toContain(`"${name}?hash"`)
            expect(rendered?.code).not.toMatch(
                new RegExp(`'\\.\\.?/(?:\\w+/)*${path.split('/').at(-1)}'`),
            )
        }
    })

    test('get URLs relative to the chunk that loads them', () => {
        const code =
            'const glue = new URL(\n/* @vite-ignore */\n"./pkg/rentnerpdf_wasm.js", import.meta.url).href'
        for (const [fileName, url] of [
            ['assets/pdf.worker.js', 'rentnerpdf_wasm.js?hash'],
            ['pdf.worker.js', 'assets/rentnerpdf_wasm.js?hash'],
            ['js/pdf/worker.js', '../../assets/rentnerpdf_wasm.js?hash'],
        ] as const)
            expect(renderInWorker(code, fileName).rendered).toEqual({
                code: `const glue = new URL(\n/* @vite-ignore */\n"${url}", import.meta.url).href`,
                map: null,
            })
    })

    test('leave out chunks that do not load them', () => {
        for (const code of [
            'export const text = "./pkg/rentnerpdf_wasm.js"',
            'new URL("./pkg/other.js", import.meta.url)',
            'new URL("./rentnerpdf_wasm_bg.wasm", import.meta.url)',
            'new URL("https://cdn.example/pkg/rentnerpdf_wasm.js")',
        ])
            expect(renderInWorker(code)).toEqual({
                rendered: null,
                emitted: [],
            })
    })

    test('belong to client bundles, never to server bundles', () => {
        const code =
            "new URL('../wasm/pkg/rentnerpdf_invoice.wasm', import.meta.url)"
        for (const { consumer, ssr, files } of [
            { consumer: 'client', ssr: false, files: 1 },
            { consumer: 'server', ssr: false, files: 0 },
            // Before the environment API, a flag marks server builds.
            { consumer: undefined, ssr: false, files: 1 },
            { consumer: undefined, ssr: true, files: 0 },
        ] as const) {
            const plugin = rentnerPdf()
            plugin.configResolved({ command: 'build', build: { ssr } })
            const { context, emitted } = chunkContext(consumer)
            plugin.renderChunk.call(context, code, { fileName: 'index.js' })
            expect(emitted).toHaveLength(files)
        }
    })
})

/** The URL that Vite serves for a request of the development server. */
function served(url: string, base = '/', cacheDir = '/app/node_modules/.vite') {
    const request = { url }
    let passedOn = 0
    rentnerPdf().configureServer({
        config: { base, cacheDir },
        middlewares: {
            use: (handler) => handler(request, {}, () => (passedOn += 1)),
        },
    })
    expect(passedOn).toBe(1)
    return request.url
}

describe('engine files of the development server', () => {
    test('come from the installed package for the pre-bundled one', () => {
        expect(fileURLToPath(source).replaceAll('\\', '/')).toBe(packageRoot)
        const root = `/@fs/${encodeURI(packageRoot).replace(/^\//, '')}`
        const cache = '/node_modules/.vite'
        expect(served(`${cache}/deps/pkg/rentnerpdf_wasm.js`)).toBe(
            `${root}wasm/pkg/rentnerpdf_wasm.js`,
        )
        expect(served(`${cache}/fonts/NotoSans-Bold.ttf?v=1`)).toBe(
            `${root}fonts/NotoSans-Bold.ttf`,
        )
        expect(
            served(`/app${cache}/wasm/pkg/rentnerpdf_invoice.wasm`, '/app/'),
        ).toBe(`/app${root}wasm/pkg/rentnerpdf_invoice.wasm`)
    })

    test('leave other requests alone', () => {
        for (const url of [
            '/',
            '/node_modules/.vite/deps/react.js?v=1',
            '/node_modules/@rentnerkev/pdf/dist/wasm/pkg/rentnerpdf_wasm.js',
            '/rentnerpdf/fonts/NotoSans-Bold.ttf',
        ])
            expect(served(url)).toBe(url)
    })
})
