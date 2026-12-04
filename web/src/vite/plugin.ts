import { createRequire } from 'node:module'
import { join } from 'node:path'
import {
    clientEngineMessage,
    clientEngineUse,
    displayId,
} from './client-bundle.ts'
import type {
    BundleContextLike,
    EnvironmentLike,
    NitroLike,
    RentnerPdfViteOptions,
    RentnerPdfVitePlugin,
    ResolveContextLike,
} from './Types/plugin.ts'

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

const installed = (require: NodeJS.Require, name: string): boolean => {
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
const serverEntryMessage = (
    source: string,
    importer: string | undefined,
): string =>
    `${importer ?? 'A module'} imports ${source} into a client bundle. RentnerPDF renders on the server: import it from server functions, server routes or other server-only modules. Type-only imports (\`import type\`) are fine.`

/** Whether a hook runs for the client: by environment, else by the build flag. */
const isClient = (
    environment: EnvironmentLike | undefined,
    ssr: boolean,
): boolean =>
    environment === undefined ? !ssr : environment.config.consumer === 'client'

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
 * ```ts
 * import { rentnerPdf } from '@rentnerkev/pdf/vite'
 *
 * export default defineConfig({ plugins: [rentnerPdf(), tanstackStart(), nitro()] })
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted: it follows
 * Nitro's module API, which still changes quickly.
 */
export function rentnerPdf(
    options: RentnerPdfViteOptions = {},
): RentnerPdfVitePlugin {
    let build = false
    let ssr = false
    let worker = false
    let root: string | undefined
    return {
        name: 'rentnerpdf',
        enforce: 'pre',
        nitro: { name: 'rentnerpdf', setup: addNitroTraceDeps },
        configResolved(config) {
            build = config.command === 'build'
            ssr = Boolean(config.build?.ssr)
            worker = config.isWorker === true
            root = config.root
        },
        resolveId(
            this: ResolveContextLike,
            source: string,
            importer: string | undefined,
            resolveOptions?: { readonly ssr?: boolean },
        ) {
            // Only builds: the dev server's dependency scan also visits
            // server-only files that the framework compiler strips later.
            if (!build || !serverEntries.has(source)) return null
            const client =
                this.environment === undefined
                    ? resolveOptions?.ssr !== true
                    : this.environment.config.consumer === 'client'
            if (client) this.error(serverEntryMessage(source, importer))
            return null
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
