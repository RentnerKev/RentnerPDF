// The client bundle check of the Vite plugin: client code may import the
// package for its components, factories and preview helpers, but the
// engine must not survive tree shaking in a client bundle. It reads only
// what Rollup and Rolldown report after bundling: the modules each chunk
// renders and the importers of each module.
import { dirname, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import type {
    ModuleInfoLike,
    OutputBundleLike,
    RenderedModuleLike,
} from './Types/plugin.types.ts'

/**
 * The package modules that load the engine: the backend selection behind
 * `createEngine()`, `render()` and `renderToPdf()`, the backends, the
 * native and WebAssembly loaders and the default fonts.
 */
const engineModule =
    /^(?:engine\/backend|engine\/backends\/[\w-]+|engine\/default-fonts|native\/loader|wasm\/loader)$/

/** The render worker's runtime: the engine it pulls in runs in a Web Worker. */
const workerRuntime = 'worker/serve'

/** The package's entry modules, which re-export the names apps import. */
const entryModule =
    /^(?:index|browser|react|worker|jsx-runtime|jsx-dev-runtime)$/

function slashes(path: string): string {
    return path.replaceAll('\\', '/')
}

/** The package's compiled modules: the directory above this one. */
export const packageRoot = `${slashes(dirname(dirname(fileURLToPath(import.meta.url))))}/`

function comparable(path: string): string {
    return process.platform === 'win32' ? path.toLowerCase() : path
}

/**
 * A module's path inside the package without its extension, such as
 * `engine/backend`, or `undefined` for modules of the app and of other
 * packages. Installed copies are found by their path; a linked checkout by
 * this module's location.
 */
export function packageModulePath(
    id: string,
    packageDir: string = packageRoot,
): string | undefined {
    const path = slashes(id).replace(/[?#].*$/, '')
    const inPackage =
        /\/@rentnerkev\/pdf\/dist\/(.+)$/.exec(path)?.[1] ??
        (comparable(path).startsWith(comparable(packageDir))
            ? path.slice(packageDir.length)
            : undefined)
    return inPackage?.replace(/\.[cm]?[jt]sx?$/, '')
}

/** Engine code in a client bundle and the app modules that import it. */
interface ClientEngineUse {
    /** The rendered engine modules. */
    readonly engine: readonly string[]
    /** The app modules (outside the package) through which the engine is imported. */
    readonly importers: readonly string[]
}

function escape(name: string): string {
    return name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
}

/**
 * Finds engine modules that survived tree shaking in `bundle` and walks up
 * the import graph to the app modules that import them, through package
 * modules the bundle renders and the package's entries. Paths through the
 * render worker's runtime end there: a worker bundle may hold the engine.
 * Returns `undefined` when the bundle holds no engine code outside one.
 */
export function clientEngineUse(
    bundle: OutputBundleLike,
    moduleInfo: (id: string) => ModuleInfoLike | null,
    packageDir?: string,
): ClientEngineUse | undefined {
    const rendered = new Map<string, RenderedModuleLike>()
    for (const file of Object.values(bundle)) {
        if (file.type !== 'chunk') continue
        for (const [id, module] of Object.entries(file.modules))
            if (module.renderedLength > 0) rendered.set(id, module)
    }
    const engine = [...rendered.keys()].filter((id) =>
        engineModule.test(packageModulePath(id, packageDir) ?? ''),
    )
    if (engine.length === 0) return undefined

    const importers = new Set<string>()
    // Names of the package's engine path the app may call, such as
    // `createEngine` or `renderToPdf`: they tell the importers that use the
    // engine from those that import other parts of the same entry.
    const names = new Set<string>()
    const seen = new Set(engine)
    const queue = [...engine]
    // A package module without importers is an entry of the build itself.
    let unattributed = false
    for (let id = queue.pop(); id !== undefined; id = queue.pop()) {
        const path = packageModulePath(id, packageDir)
        if (path === undefined) {
            importers.add(id)
            continue
        }
        if (path === workerRuntime) continue
        const entry = entryModule.test(path)
        // Tree shaking dropped this module: no engine code passes through it.
        if (!entry && !rendered.has(id)) continue
        if (!entry)
            for (const name of rendered.get(id)?.renderedExports ?? [])
                names.add(name)
        const info = moduleInfo(id)
        const parents = [
            ...(info?.importers ?? []),
            ...(info?.dynamicImporters ?? []),
        ]
        if (parents.length === 0) unattributed = true
        for (const parent of parents) {
            if (seen.has(parent)) continue
            seen.add(parent)
            queue.push(parent)
        }
    }
    if (importers.size === 0 && !unattributed) return undefined
    // Prefer the importers the bundle renders, then those that name the
    // engine path; fall back to all of them rather than to none.
    const renderedImporters = [...importers].filter((id) => rendered.has(id))
    const candidates =
        renderedImporters.length > 0 ? renderedImporters : [...importers]
    const pattern =
        names.size === 0
            ? undefined
            : new RegExp(`\\b(?:${[...names].map(escape).join('|')})\\b`)
    const users = candidates.filter(
        (id) => pattern?.test(moduleInfo(id)?.code ?? '') === true,
    )
    return {
        engine,
        importers: (users.length > 0 ? users : candidates).toSorted(),
    }
}

/**
 * A module id as the error names it: relative to the project root, without
 * the query of a framework's virtual module (`?tsr-split=component`).
 */
export function displayId(id: string, root: string | undefined): string {
    const path = slashes(id)
        .replace(/^\0/, '')
        .replace(/[?#].*$/, '')
    if (root === undefined) return path
    const local = slashes(relative(slashes(root), path))
    return local.startsWith('../') || local === '' ? path : local
}

/** The build error for engine code in a client bundle. */
export function clientEngineMessage(importers: readonly string[]): string {
    const subject =
        importers.length === 0
            ? 'A module imports'
            : importers.length === 1
              ? `${importers[0]} imports`
              : `${importers.join(', ')} import`
    return `${subject} the RentnerPDF engine (createEngine(), render() or renderToPdf()) into a client bundle. RentnerPDF renders on the server: call it from server functions, server routes or other server-only modules. Components, factories, usePdf(), <PdfPreview> and createWorkerEngine() are fine in client code; to render on WebAssembly in the browser on purpose, use rentnerPdf({ client: 'allow' }).`
}
