import { describe, expect, test } from 'bun:test'
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'
import { vitePlugin } from '../../vite/plugin.ts'
import { packageRoot } from '../../vite/client-bundle.ts'
import type { RenderChunkContextLike } from '../../vite/Types/engine-files.types.ts'

const source = new URL('../../', import.meta.url)

/** The engine files with their size in the package. */
const engineFiles = [
    'fonts/NotoSans-Bold.ttf',
    'fonts/NotoSans-BoldItalic.ttf',
    'fonts/NotoSans-Italic.ttf',
    'fonts/NotoSans-Regular.ttf',
    'wasm/pkg/rentnerpdf_browser.wasm',
    'wasm/pkg/rentnerpdf_dictionary_khmer.bin',
    'wasm/pkg/rentnerpdf_dictionary_lao.bin',
    'wasm/pkg/rentnerpdf_dictionary_myanmar.bin',
    'wasm/pkg/rentnerpdf_dictionary_thai.bin',
    'wasm/pkg/rentnerpdf_invoice.wasm',
    'wasm/pkg/rentnerpdf_wasm.js',
    'wasm/pkg/rentnerpdf_wasm_bg.wasm',
    'wasm/pkg/rentnerpdf_worker.js',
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

/** A module of the installed package. */
const packageModule = '/app/node_modules/@rentnerkev/pdf/dist/wasm/loader.js'

/** What the plugin for worker bundles makes of a chunk with one module. */
function renderInWorker(
    code: string,
    { id = packageModule, fileName = 'assets/pdf.worker.js' } = {},
) {
    const plugin = vitePlugin().config().worker.plugins()[0]!
    const { context, emitted } = chunkContext('client')
    const transformed = plugin.transform(code, id)?.code ?? code
    const rendered = plugin.renderChunk.call(context, transformed, { fileName })
    return { code: rendered?.code ?? transformed, emitted }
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
        expect(modules).toHaveLength(4)

        const { code, emitted } = renderInWorker(modules.join('\n'))
        const sorted = emitted.toSorted((left, right) =>
            left.name < right.name ? -1 : 1,
        )
        expect(sorted).toEqual(
            engineFiles.map(({ name, bytes }) => ({ name, bytes })),
        )
        for (const { name, path } of engineFiles) {
            expect(code).toContain(`"${name}?hash"`)
            expect(code).not.toMatch(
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
            expect(renderInWorker(code, { fileName }).code).toBe(
                `const glue = new URL(\n/* @vite-ignore */\n"${url}", import.meta.url).href`,
            )
    })

    test('leave out chunks that do not load them', () => {
        for (const code of [
            'export const text = "./pkg/rentnerpdf_wasm.js"',
            "new URL(/* @vite-ignore */ './pkg/other.js', import.meta.url)",
            "new URL(/* @vite-ignore */ './rentnerpdf_wasm_bg.wasm', import.meta.url)",
        ])
            expect(renderInWorker(code)).toEqual({ code, emitted: [] })
    })

    test('never replace files of the same name in the app', () => {
        const code = [
            "new URL('./fonts/NotoSans-Regular.ttf', fontCdnBase)",
            "new URL(/* @vite-ignore */ './fonts/NotoSans-Regular.ttf', import.meta.url)",
        ].join('\n')
        for (const id of [
            '/app/src/fonts.ts',
            '/app/node_modules/other/dist/wasm/loader.js',
        ])
            expect(renderInWorker(code, { id })).toEqual({ code, emitted: [] })
    })

    test('belong to client bundles, never to server bundles', () => {
        const code =
            "new URL(/* @vite-ignore */ '../wasm/pkg/rentnerpdf_invoice.wasm', import.meta.url)"
        for (const { consumer, ssr, files } of [
            { consumer: 'client', ssr: false, files: 1 },
            { consumer: 'server', ssr: false, files: 0 },
            // Before the environment API, a flag marks server builds.
            { consumer: undefined, ssr: false, files: 1 },
            { consumer: undefined, ssr: true, files: 0 },
        ] as const) {
            const plugin = vitePlugin()
            plugin.configResolved({ command: 'build', build: { ssr } })
            const { context, emitted } = chunkContext(consumer)
            const marked = plugin.transform.call(context, code, packageModule, {
                ssr,
            })
            expect(marked === null).toBe(files === 0)
            const chunk = marked?.code ?? code
            plugin.renderChunk.call(context, chunk, { fileName: 'index.js' })
            expect(emitted).toHaveLength(files)
        }
    })

    test('keep their URLs in vite dev', () => {
        const plugin = vitePlugin()
        plugin.configResolved({ command: 'serve' })
        const { context } = chunkContext('client')
        const code = "new URL(/* @vite-ignore */ '../fonts/NotoSans-Bold.ttf')"
        expect(plugin.transform.call(context, code, packageModule)).toBeNull()
    })
})

/** The URL that Vite serves for a request of the development server. */
function served(
    url: string,
    { base = '/', root = '/app', cacheDir = '/app/node_modules/.vite' } = {},
) {
    const request = { url }
    let passedOn = 0
    vitePlugin().configureServer({
        config: { base, root, cacheDir },
        middlewares: {
            use: (handler) => handler(request, {}, () => (passedOn += 1)),
        },
    })
    expect(passedOn).toBe(1)
    return request.url
}

describe('engine files of the development server', () => {
    const files = `/@fs/${encodeURI(packageRoot).replace(/^\//, '')}`

    test('come from the installed package for the pre-bundled one', () => {
        expect(fileURLToPath(source).replaceAll('\\', '/')).toBe(packageRoot)
        const cache = '/node_modules/.vite'
        expect(served(`${cache}/deps/pkg/rentnerpdf_wasm.js`)).toBe(
            `${files}wasm/pkg/rentnerpdf_wasm.js`,
        )
        expect(served(`${cache}/fonts/NotoSans-Bold.ttf?v=1`)).toBe(
            `${files}fonts/NotoSans-Bold.ttf`,
        )
        expect(
            served(`/base${cache}/wasm/pkg/rentnerpdf_invoice.wasm`, {
                base: '/base/',
            }),
        ).toBe(`/base${files}wasm/pkg/rentnerpdf_invoice.wasm`)
    })

    test('come from there for a cache folder outside the root', () => {
        const url = '/fonts/NotoSans-Bold.ttf'
        for (const [cacheDir, cache] of [
            ['/app/node_modules/.vite', '/@fs/app/node_modules/.vite'],
            ['C:/My App/ä/.vite', '/@fs/C:/My%20App/%C3%A4/.vite'],
        ] as const)
            expect(
                served(`${cache}${url}`, { root: '/app/client', cacheDir }),
            ).toBe(`${files}fonts/NotoSans-Bold.ttf`)
    })

    test('leave other requests alone', () => {
        for (const url of [
            '/',
            '/node_modules/.vite/deps/react.js?v=1',
            '/node_modules/@rentnerkev/pdf/dist/wasm/pkg/rentnerpdf_wasm.js',
            '/rentnerpdf/fonts/NotoSans-Bold.ttf',
            '/download/.vite/NotoSans-Bold.ttf',
            '/node_modules/.vite/%E0%A4%A/NotoSans-Bold.ttf',
        ])
            expect(served(url)).toBe(url)
    })
})
