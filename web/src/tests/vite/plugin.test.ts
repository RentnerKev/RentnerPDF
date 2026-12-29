import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { rentnerPdf } from '../../vite.ts'
import { packageRoot } from '../../vite/client-bundle.ts'
import { NITRO_TRACE_DEPS, vitePlugin } from '../../vite/plugin.ts'
import type { NitroOptionsLike } from '../../vite/Types/plugin.types.ts'

// A throwaway project with React installed and one without it.
let withReact: string
let withoutReact: string

beforeAll(() => {
    withReact = mkdtempSync(join(tmpdir(), 'rentnerpdf-vite-react-'))
    withoutReact = mkdtempSync(join(tmpdir(), 'rentnerpdf-vite-plain-'))
    for (const project of [withReact, withoutReact])
        writeFileSync(join(project, 'package.json'), '{"type":"module"}')
    for (const name of ['react', 'react-dom']) {
        const directory = join(withReact, 'node_modules', name)
        mkdirSync(directory, { recursive: true })
        writeFileSync(
            join(directory, 'package.json'),
            JSON.stringify({ name, version: '19.3.1', main: 'index.js' }),
        )
    }
})

afterAll(() => {
    for (const project of [withReact, withoutReact])
        rmSync(project, { recursive: true, force: true })
})

test('the public function returns the plugin with its hooks', () => {
    const plugin = rentnerPdf()
    expect(plugin.name).toBe('rentnerpdf')
    expect(Object.keys(plugin)).toEqual(Object.keys(vitePlugin()))
})

function setup(options: NitroOptionsLike): NitroOptionsLike {
    vitePlugin().nitro.setup({ options })
    return options
}

describe('Nitro module', () => {
    test('keeps RentnerPDF and React external in the server output', () => {
        expect(setup({ rootDir: withReact }).traceDeps).toEqual([
            ...NITRO_TRACE_DEPS,
        ])
    })

    test('keeps the app traceDeps and adds each package once', () => {
        const pattern = /^@app\//
        const options = setup({
            rootDir: withReact,
            traceDeps: ['sharp', pattern, 'react'],
        })
        expect(options.traceDeps).toEqual([
            'sharp',
            pattern,
            'react',
            '@rentnerkev/pdf',
            'react-dom',
        ])
        vitePlugin().nitro.setup({ options })
        expect(options.traceDeps).toHaveLength(5)
    })

    test('leaves React alone in projects without it', () => {
        expect(setup({ rootDir: withoutReact }).traceDeps).toEqual([
            '@rentnerkev/pdf',
        ])
    })
})

/** Runs the plugin's resolveId as Vite would; returns the build error. */
function resolve(
    command: 'build' | 'serve',
    consumer: 'client' | 'server' | undefined,
    source: string,
    ssr?: boolean,
    client?: 'error' | 'allow',
): string | null {
    const plugin = vitePlugin(client === undefined ? {} : { client })
    plugin.configResolved({ command })
    try {
        void plugin.resolveId.call(
            {
                ...(consumer === undefined
                    ? {}
                    : { environment: { config: { consumer } } }),
                error(message: string): never {
                    throw new Error(message)
                },
                resolve: async () => null,
            },
            source,
            '/app/src/routes/invoice.tsx',
            ssr === undefined ? undefined : { ssr },
        )
        return null
    } catch (error) {
        return error instanceof Error ? error.message : String(error)
    }
}

describe('server entries in client builds', () => {
    test('fail at resolve time, also with client: allow', () => {
        for (const source of ['@rentnerkev/pdf/node', '@rentnerkev/pdf/ai']) {
            const message = `/app/src/routes/invoice.tsx imports ${source} into a client bundle. RentnerPDF renders on the server: import it from server functions, server routes or other server-only modules. Type-only imports (\`import type\`) are fine.`
            expect(resolve('build', 'client', source)).toBe(message)
            expect(resolve('build', 'client', source, undefined, 'allow')).toBe(
                message,
            )
            expect(resolve('build', 'server', source)).toBeNull()
            expect(resolve('serve', 'client', source)).toBeNull()
        }
    })

    test('leave the engine entries to the bundle check', () => {
        for (const source of [
            '@rentnerkev/pdf',
            '@rentnerkev/pdf/react',
            '@rentnerkev/pdf/tailwind.css',
            '@rentnerkev/pdf/jsx-runtime',
            'react',
        ])
            expect(resolve('build', 'client', source)).toBeNull()
    })

    test('fall back to the ssr flag before the environment API', () => {
        const source = '@rentnerkev/pdf/node'
        expect(resolve('build', undefined, source, true)).toBeNull()
        expect(resolve('build', undefined, source)).toContain(
            'into a client bundle',
        )
    })
})

const pageModules = `${packageRoot}vite/page/`

/** The modules that one server resolves, and those it asks Vite for. */
function devServer(command: 'build' | 'serve' = 'serve', hmr?: boolean) {
    const plugin = vitePlugin()
    plugin.configResolved({ command, server: { hmr } })
    const asked: string[] = []
    function resolveIn(
        consumer: 'client' | 'server',
        source: string,
        importer = '/app/src/routes/invoice.tsx',
        scan = false,
    ) {
        return plugin.resolveId.call(
            {
                environment: { config: { consumer } },
                error(message: string): never {
                    throw new Error(message)
                },
                async resolve(name, user) {
                    asked.push(`${name} for ${user}`)
                    return { id: `/app/.vite/deps/${name}` }
                },
            },
            source,
            importer,
            { scan },
        )
    }
    return { asked, resolveIn }
}

describe('the pages of the dev server', () => {
    test('get components that follow the documents', () => {
        const { resolveIn } = devServer()
        expect(resolveIn('client', '@rentnerkev/pdf/react')).toBe(
            `${pageModules}react.ts`,
        )
        expect(resolveIn('client', '@rentnerkev/pdf/viewer')).toBe(
            `${pageModules}viewer.ts`,
        )
    })

    test('get everything else from Vite', () => {
        const { resolveIn } = devServer()
        for (const source of [
            '@rentnerkev/pdf',
            '@rentnerkev/pdf/viewer/core',
            'react',
        ])
            expect(resolveIn('client', source)).toBeNull()
        // The server and the scan for dependencies need the package itself.
        const source = '@rentnerkev/pdf/react'
        expect(resolveIn('server', source)).toBeNull()
        expect(resolveIn('client', source, undefined, true)).toBeNull()
        expect(devServer('build').resolveIn('client', source)).toBeNull()
        // Vitest has no pages that could hear of a change.
        expect(devServer('serve', false).resolveIn('client', source)).toBeNull()
    })

    test('share the package and React with the app', async () => {
        const { asked, resolveIn } = devServer()
        const page = `${pageModules}viewer.ts`
        await resolveIn('client', '@rentnerkev/pdf/viewer')
        expect(
            await resolveIn('client', '@rentnerkev/pdf/viewer', page),
        ).toEqual({ id: '/app/.vite/deps/@rentnerkev/pdf/viewer' })
        await resolveIn(
            'client',
            'react',
            `${pageModules}Components/PdfViewer.ts`,
        )
        expect(asked).toEqual([
            '@rentnerkev/pdf/viewer for /app/src/routes/invoice.tsx',
            'react for /app/src/routes/invoice.tsx',
        ])
        expect(
            await resolveIn('client', './Components/PdfViewer.ts', page),
        ).toBeNull()
    })

    test('hear of a change on the server, but builds do not', async () => {
        for (const [command, expected] of [
            ['serve', ['rentnerpdf:document-change']],
            ['build', []],
        ] as const) {
            const plugin = vitePlugin()
            plugin.configResolved({ command })
            const events: string[] = []
            const moduleGraph = { getModuleById: () => undefined }
            const hot = {
                send: ({ event }: { readonly event: string }) =>
                    void events.push(event),
            }
            const server = {
                config: { consumer: 'server' as const },
                moduleGraph,
                hot,
            }
            plugin.configureServer({
                config: { base: '/', root: '/app', cacheDir: '/app/.vite' },
                environments: {
                    client: { ...server, config: { consumer: 'client' } },
                },
                middlewares: { use: () => undefined },
            })
            const id = '/app/src/pdf/invoice.tsx'
            const code = `import { Document } from '@rentnerkev/pdf/react'`
            expect(
                plugin.transform.call({ environment: server }, code, id),
            ).toBeNull()
            const modules = [
                {
                    id,
                    importers: new Set<never>(),
                    importedModules: new Set<never>(),
                },
            ]
            expect(
                plugin.hotUpdate.call({ environment: server }, { modules }),
            ).toBeUndefined()
            // eslint-disable-next-line no-await-in-loop -- One server at a time.
            await Bun.sleep(100)
            expect(events).toEqual([...expected])
        }
    })
})

/** A module of a simulated bundle: whether it renders and who imports it. */
interface TestModule {
    readonly rendered?: number
    readonly exports?: readonly string[]
    readonly importers?: readonly string[]
    readonly code?: string
}

const pdf = '/app/node_modules/@rentnerkev/pdf/dist'

/** The package's engine path as a client bundle that calls createEngine() renders it. */
const enginePath: Record<string, TestModule> = {
    [`${pdf}/native/loader.js`]: {
        exports: ['nativeBinding'],
        importers: [`${pdf}/engine/backend.js`],
    },
    [`${pdf}/wasm/loader.js`]: {
        exports: ['loadWasmBinding'],
        importers: [`${pdf}/engine/backend.js`, `${pdf}/worker/serve.js`],
    },
    [`${pdf}/engine/backend.js`]: {
        exports: ['loadBackend'],
        importers: [`${pdf}/engine/create-engine.js`],
    },
    [`${pdf}/engine/default-fonts.js`]: {
        exports: ['loadDefaultFonts'],
        importers: [`${pdf}/engine/create-engine.js`, `${pdf}/worker/serve.js`],
    },
    [`${pdf}/engine/create-engine.js`]: {
        exports: ['createEngine'],
        importers: [`${pdf}/index.js`, `${pdf}/engine/render.js`],
    },
    [`${pdf}/engine/render.js`]: {
        rendered: 0,
        importers: [`${pdf}/index.js`, `${pdf}/react/render.js`],
    },
    [`${pdf}/react/render.js`]: {
        rendered: 0,
        importers: [`${pdf}/react.js`],
    },
}

/** Client-safe modules: components, factories, preview helpers, worker client. */
const clientSafe: Record<string, TestModule> = {
    [`${pdf}/components/components.js`]: {
        exports: ['Document', 'Page', 'Text'],
        importers: [`${pdf}/index.js`],
    },
    [`${pdf}/ir/factories.js`]: {
        exports: ['document', 'page', 'text'],
        importers: [`${pdf}/index.js`],
    },
    [`${pdf}/react/Hooks/usePdf.js`]: {
        exports: ['usePdf'],
        importers: [
            `${pdf}/react.js`,
            `${pdf}/react/Components/PdfPreview/PdfPreview.js`,
        ],
    },
    [`${pdf}/react/Components/PdfPreview/PdfPreview.js`]: {
        exports: ['PdfPreview'],
        importers: [`${pdf}/react.js`],
    },
    [`${pdf}/worker/client.js`]: {
        exports: ['createWorkerEngine'],
        importers: [`${pdf}/index.js`],
    },
}

const entries: Record<string, TestModule> = {
    [`${pdf}/index.js`]: {
        rendered: 0,
        importers: [
            '/app/src/routes/outline.tsx',
            '/app/src/routes/preview.tsx',
            '/app/src/routes/admin.tsx',
        ],
    },
    [`${pdf}/react.js`]: {
        rendered: 0,
        importers: ['/app/src/routes/preview.tsx'],
    },
}

const pages: Record<string, TestModule> = {
    '/app/src/routes/outline.tsx': {
        code: "import { Document, Page, Text, renderToIrSync } from '@rentnerkev/pdf'",
    },
    '/app/src/routes/preview.tsx': {
        code: "import { PdfPreview, usePdf } from '@rentnerkev/pdf/react'\nimport { createWorkerEngine } from '@rentnerkev/pdf'",
    },
    '/app/src/routes/admin.tsx?tsr-split=component': {
        code: "import { createEngine } from '@rentnerkev/pdf'\nawait createEngine()",
    },
}

/**
 * Runs generateBundle of the public function's plugin on a bundle of one
 * chunk; returns the build error.
 */
function checkBundle(
    modules: Record<string, TestModule>,
    {
        client,
        consumer = 'client',
        command = 'build',
        isWorker,
    }: {
        client?: 'error' | 'allow'
        consumer?: 'client' | 'server'
        command?: 'build' | 'serve'
        isWorker?: boolean
    } = {},
): string | null {
    // The public type hides the hooks, which Vite calls all the same.
    const plugin = rentnerPdf(
        client === undefined ? undefined : { client },
    ) as ReturnType<typeof vitePlugin>
    plugin.configResolved({
        command,
        root: '/app',
        ...(isWorker === undefined ? {} : { isWorker }),
    })
    // The admin page's split component module is imported by the route.
    const graph: Record<string, TestModule> = {
        ...modules,
        [`${pdf}/index.js`]: {
            ...entries[`${pdf}/index.js`],
            importers: [
                '/app/src/routes/outline.tsx',
                '/app/src/routes/admin.tsx?tsr-split=component',
            ],
        },
    }
    try {
        plugin.generateBundle.call(
            {
                environment: { config: { consumer } },
                getModuleInfo: (id) => {
                    const module = graph[id]
                    return module === undefined
                        ? null
                        : {
                              code: module.code ?? '',
                              importers: module.importers ?? [],
                              dynamicImporters: [],
                          }
                },
                error(message: string): never {
                    throw new Error(message)
                },
            },
            {},
            {
                'assets/index.js': {
                    type: 'chunk',
                    fileName: 'assets/index.js',
                    modules: Object.fromEntries(
                        Object.entries(modules).map(([id, module]) => [
                            id,
                            {
                                renderedLength: module.rendered ?? 100,
                                renderedExports: module.exports ?? [],
                            },
                        ]),
                    ),
                },
                'assets/pdf.worker.js': {
                    type: 'asset',
                    fileName: 'assets/pdf.worker.js',
                },
            },
        )
        return null
    } catch (error) {
        return error instanceof Error ? error.message : String(error)
    }
}

const outline = {
    ...entries,
    ...clientSafe,
    '/app/src/routes/outline.tsx': pages['/app/src/routes/outline.tsx'] ?? {},
}

const preview = {
    ...entries,
    ...clientSafe,
    '/app/src/routes/preview.tsx': pages['/app/src/routes/preview.tsx'] ?? {},
}

/** The engine path with nothing rendered: tree shaking dropped it. */
const shaken = Object.fromEntries(
    Object.entries(enginePath).map(([id, module]) => [
        id,
        { ...module, rendered: 0 },
    ]),
)

describe('client bundle check', () => {
    test('allows components, factories, usePdf, PdfPreview and the worker client', () => {
        expect(checkBundle(outline)).toBeNull()
        expect(checkBundle(preview)).toBeNull()
        expect(checkBundle({ ...outline, ...shaken })).toBeNull()
    })

    test('fails when the engine survives and names the module that uses it', () => {
        const message = checkBundle({
            ...outline,
            ...enginePath,
            ...pages,
        })
        expect(message).toBe(
            "src/routes/admin.tsx imports the RentnerPDF engine (createEngine(), render() or renderToPdf()) into a client bundle. RentnerPDF renders on the server: call it from server functions, server routes or other server-only modules. Components, factories, usePdf(), <PdfPreview> and createWorkerEngine() are fine in client code; to render on WebAssembly in the browser on purpose, use rentnerPdf({ client: 'allow' }).",
        )
    })

    test('names every importer when none mentions the engine', () => {
        const message = checkBundle({
            ...outline,
            ...enginePath,
            '/app/src/routes/admin.tsx?tsr-split=component': {
                code: "import * as engine from '@rentnerkev/pdf'",
            },
        })
        expect(message).toStartWith(
            'src/routes/admin.tsx, src/routes/outline.tsx import the RentnerPDF engine',
        )
    })

    test('allows the engine that only the render worker runtime pulls in', () => {
        expect(
            checkBundle({
                ...outline,
                [`${pdf}/wasm/loader.js`]: {
                    exports: ['loadWasmBinding'],
                    importers: [`${pdf}/worker/serve.js`],
                },
                [`${pdf}/worker/serve.js`]: {
                    exports: ['serveRenderWorker'],
                    importers: ['/app/src/pdf.worker.ts'],
                },
            }),
        ).toBeNull()
    })

    test("leaves out client: 'allow', server builds, worker builds and the dev server", () => {
        const bundle = { ...outline, ...enginePath, ...pages }
        expect(checkBundle(bundle, { client: 'allow' })).toBeNull()
        expect(checkBundle(bundle, { consumer: 'server' })).toBeNull()
        expect(checkBundle(bundle, { isWorker: true })).toBeNull()
        expect(checkBundle(bundle, { command: 'serve' })).toBeNull()
    })
})
