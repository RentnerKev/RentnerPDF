import { createRequire } from 'node:module'
import { join } from 'node:path'
import {
    clientEngineMessage,
    clientEngineUse,
    displayId,
} from './client-bundle.ts'
import { documentChanges } from './document-changes.ts'
import {
    markEngineFiles,
    renderEngineFiles,
    servedEngineFile,
    workerEngineFiles,
} from './engine-files.ts'
import { pageModuleResolver } from './page-modules.ts'
import type { RenderChunkContextLike } from './Types/engine-files.types.ts'
import type { EnvironmentLike } from './Types/environment.types.ts'
import type {
    BundleContextLike,
    NitroLike,
    RentnerPdfViteOptions,
    RentnerPdfVitePlugin,
    RentnerPdfVitePluginHooks,
    ResolveContextLike,
} from './Types/plugin.types.ts'

/** Entry points that read files; never part of a client bundle. */
const serverEntries = new Set(['@rentnerkev/pdf/node', '@rentnerkev/pdf/ai'])

/**
 * Packages Nitro must keep out of its server bundle and copy to
 * `.output/server/node_modules`: the engine reads its fonts and native
 * addon next to its own files, and the React path must share the app's
 * React (`react-dom/static` from one copy, hooks from another fail).
 */
export const NITRO_TRACE_DEPS = Object.freeze([
    '@rentnerkev/pdf',
    'react',
    'react-dom',
])

function installed(require: NodeJS.Require, name: string): boolean {
    try {
        require.resolve(`${name}/package.json`)
        return true
    } catch {
        return false
    }
}

/** Adds the server packages to Nitro's `traceDeps`, once each. */
function addNitroTraceDeps({ options }: NitroLike): void {
    const rootDir = options.rootDir ?? process.cwd()
    // Resolve against the application that owns the Nitro build.
    let require: NodeJS.Require | undefined
    try {
        require = createRequire(join(rootDir, 'package.json'))
    } catch {
        // A root without a valid absolute path cannot resolve React.
    }
    const traceDeps = options.traceDeps ?? []
    const additions = NITRO_TRACE_DEPS.filter(
        (name) =>
            !traceDeps.includes(name) &&
            (name === '@rentnerkev/pdf' ||
                (require !== undefined && installed(require, name))),
    )
    options.traceDeps = [...traceDeps, ...additions]
}

/** The build error for a file-reading entry in a client bundle. */
function serverEntryMessage(
    source: string,
    importer: string | undefined,
): string {
    return `${importer ?? 'A module'} imports ${source} into a client bundle. RentnerPDF renders on the server: import it from server functions, server routes or other server-only modules. Type-only imports (\`import type\`) are fine.`
}

/** Whether a hook runs for the client: by environment, else by the build flag. */
function isClient(
    environment: EnvironmentLike | undefined,
    ssr: boolean,
): boolean {
    return environment === undefined
        ? !ssr
        : environment.config.consumer === 'client'
}

/** The plugin with the hooks that Vite and Nitro call. */
export function vitePlugin(
    options: RentnerPdfViteOptions = {},
): RentnerPdfVitePluginHooks {
    let build = false
    /** Whether open pages hear of changes. */
    let hot = false
    let ssr = false
    let worker = false
    let root: string | undefined
    const documents = documentChanges()
    const resolvePageModule = pageModuleResolver()
    return {
        name: 'rentnerpdf',
        enforce: 'pre',
        nitro: { name: 'rentnerpdf', setup: addNitroTraceDeps },
        config: () => ({ worker: { plugins: () => [workerEngineFiles()] } }),
        configResolved(config) {
            build = config.command === 'build'
            hot = !build && config.server?.hmr !== false
            ssr = Boolean(config.build?.ssr)
            worker = config.isWorker === true
            root = config.root
        },
        configureServer({ config, environments, middlewares }) {
            documents.connect(environments ?? {})
            middlewares.use((request, _response, next) => {
                request.url =
                    servedEngineFile(request.url ?? '', config) ?? request.url
                next()
            })
        },
        resolveId(
            this: ResolveContextLike,
            source: string,
            importer: string | undefined,
            resolveOptions?: {
                readonly ssr?: boolean
                readonly scan?: boolean
            },
        ) {
            const client = isClient(
                this.environment,
                resolveOptions?.ssr === true,
            )
            if (!build)
                return hot && client && !resolveOptions?.scan
                    ? resolvePageModule(this, source, importer)
                    : null
            // Only builds: the dev server's dependency scan also visits
            // server-only files that the framework compiler strips later.
            if (client && serverEntries.has(source))
                this.error(serverEntryMessage(source, importer))
            return null
        },
        transform(
            this: { readonly environment?: EnvironmentLike },
            code: string,
            id: string,
            transformOptions?: { readonly ssr?: boolean },
        ) {
            const client = isClient(
                this.environment,
                transformOptions?.ssr === true,
            )
            // `vite dev` serves the package next to its files.
            if (build) return client ? markEngineFiles(code, id) : null
            if (!id.includes('/node_modules/'))
                documents.read(code, id, client ? 'client' : 'server')
            return null
        },
        hotUpdate({ modules }) {
            documents.change(modules)
            return isClient(this.environment, false)
                ? documents.updates(modules)
                : undefined
        },
        renderChunk(this: RenderChunkContextLike, code, chunk) {
            return isClient(this.environment, ssr)
                ? renderEngineFiles(this, code, chunk)
                : null
        },
        generateBundle(this: BundleContextLike, _output, bundle) {
            if (
                !build ||
                worker ||
                options.client === 'allow' ||
                !isClient(this.environment, ssr)
            )
                return
            const use = clientEngineUse(bundle, (id) => this.getModuleInfo(id))
            if (use === undefined) return
            const importers = new Set(
                use.importers.map((id) => displayId(id, root)),
            )
            this.error(clientEngineMessage([...importers]))
        },
    }
}

/**
 * The optional Vite plugin (D-23). In Nitro builds (TanStack Start, Nitro
 * with Vite) it keeps `@rentnerkev/pdf`, `react` and `react-dom` external
 * and traced into the server output. In client builds it checks the
 * generated bundle: engine code that survives tree shaking
 * (`createEngine()`, `render()`, `renderToPdf()`) is a build error that
 * names the importing modules, while components, factories, `usePdf()`,
 * `<PdfPreview>` and `createWorkerEngine()` stay allowed, and so do worker
 * bundles that call `serveRenderWorker()`. `client: 'allow'` permits
 * WebAssembly rendering in the browser. `@rentnerkev/pdf/node` and
 * `@rentnerkev/pdf/ai` always fail in client builds.
 *
 * The plugin also serves the files for rendering in a browser, the worker,
 * the WebAssembly modules and the default fonts of the installed version: in
 * `vite dev`, and as assets of a client build whose pages or workers load
 * them. `createWorkerEngine()` needs no `assetBaseUrl` then.
 *
 * In `vite dev`, an open page follows the changes of a PDF document, also of
 * one that only the server renders: `<PdfViewer>` loads its URL again, and
 * `<PdfPreview>` renders again. The page itself does not reload.
 *
 * ```ts
 * import { rentnerPdf } from '@rentnerkev/pdf/vite'
 *
 * export default defineConfig({ plugins: [rentnerPdf(), tanstackStart(), nitro()] })
 * ```
 *
 * The configuration stays as it is when Vite or Nitro change: then the
 * plugin follows them in a new version.
 */
export function rentnerPdf(
    options?: RentnerPdfViteOptions,
): RentnerPdfVitePlugin {
    return vitePlugin(options)
}
