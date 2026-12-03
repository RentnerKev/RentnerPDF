import { expect, test } from 'bun:test'
import { isBuiltin } from 'node:module'
import { fileURLToPath } from 'node:url'

const engineModules = [
    'native/loader',
    'engine/backends/',
    'engine/default-fonts',
    'wasm/loader',
]
const defaultFontAsset = /NotoSans-[\w-]+\.ttf/

const selections = [
    {
        entry: 'index',
        symbol: 'Document',
        budget: 1024,
        excluded: ['engine/', 'native/', 'wasm/', 'jsx/evaluate'],
    },
    {
        entry: 'react',
        symbol: 'usePdf',
        budget: 4 * 1024,
        excluded: [...engineModules, 'react/render', 'react/static'],
    },
    {
        entry: 'react',
        symbol: 'PdfPreview',
        budget: 4 * 1024,
        excluded: [...engineModules, 'react/render', 'react/static'],
    },
    {
        entry: 'worker',
        symbol: 'createWorkerEngine',
        budget: 40 * 1024,
        excluded: [...engineModules, 'worker/serve'],
    },
    {
        entry: 'worker',
        symbol: 'serveRenderWorker',
        budget: 8 * 1024,
        excluded: ['jsx/evaluate', 'engine/encode', 'worker/client'],
    },
    {
        entry: 'index',
        symbol: 'createEngine',
        budget: 40 * 1024,
        excluded: ['wasm/node-path'],
    },
]

for (const { entry, symbol, budget, excluded } of selections) {
    test(`bundles only the browser code needed for ${symbol}`, async () => {
        const entryPath = fileURLToPath(
            new URL(`../../../dist/${entry}.js`, import.meta.url),
        )
        const build = await Bun.build({
            entrypoints: ['selection.ts'],
            target: 'browser',
            format: 'esm',
            minify: true,
            external: ['react', 'react-dom', 'react-dom/static'],
            metafile: true,
            plugins: [
                {
                    name: 'browser selection',
                    setup(builder) {
                        builder.onResolve(
                            { filter: /^selection\.ts$/ },
                            ({ path }) => ({ path, namespace: 'fixture' }),
                        )
                        builder.onLoad(
                            { filter: /.*/, namespace: 'fixture' },
                            () => ({
                                contents: `export { ${symbol} } from ${JSON.stringify(entryPath)}`,
                                loader: 'ts',
                            }),
                        )
                    },
                },
            ],
        })
        expect(build.success).toBe(true)
        const entryOutput = build.outputs.find(
            (output) => output.kind === 'entry-point',
        )
        const metadata: Bun.BuildMetafile | undefined = build.metafile
        if (entryOutput === undefined || metadata === undefined) {
            throw new Error('Expected a browser bundle and its metafile')
        }
        expect(build.outputs.map((output) => output.kind)).toEqual([
            'entry-point',
        ])
        expect(entryOutput.size).toBeLessThanOrEqual(budget)
        const inputs = new Set<string>()
        for (const output of Object.values(metadata.outputs)) {
            expect(output.exports).toEqual([symbol])
            expect(
                output.imports.filter(({ path }) => isBuiltin(path)),
            ).toEqual([])
            for (const [file, { bytesInOutput }] of Object.entries(
                output.inputs,
            )) {
                if (bytesInOutput > 0) inputs.add(file.replaceAll('\\', '/'))
            }
        }
        const bundled = [...inputs].filter((input) =>
            excluded.some((module) => input.includes(`dist/${module}`)),
        )
        expect(bundled).toEqual([])

        const code = await entryOutput.text()
        expect(code).not.toContain('react-dom/static')
        expect(code).not.toMatch(/node:(?:url|fs|module)|pathToFileURL/)
        if (symbol !== 'createEngine') {
            expect(code).not.toContain('rentnerpdf.linux-x64-gnu.node')
        }
        if (symbol === 'serveRenderWorker' || symbol === 'createEngine') {
            expect(code).toContain('rentnerpdf_wasm_bg.wasm')
            expect(code).toMatch(defaultFontAsset)
        } else {
            expect(code).not.toContain('rentnerpdf_wasm_bg.wasm')
            expect(code).not.toMatch(defaultFontAsset)
        }
    })
}
