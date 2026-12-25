import { existsSync, type FSWatcher, watch } from 'node:fs'
import { readFile } from 'node:fs/promises'
import { dirname, extname, join, relative, resolve, sep } from 'node:path'
import type { BuildArtifact, BunPlugin } from 'bun'
import { transform, type Transform } from 'sucrase'
import type {
    AppFileBuild,
    AppFileError,
    AppFileSummary,
} from '../src/lib/dev/Types/dev-server.types.ts'
import type {
    AppFiles,
    AppFilesOptions,
    BuildMessageLike,
} from '../../../scripts/playground/Types/playground.types.ts'

// The preview of an application's own document files
// (`bun run playground:dev -- --file <path>`). Each file is bundled for the
// browser with its imports; `@rentnerkev/pdf` stays a bare import that the
// page's import map resolves, so the documents render with the
// playground's engine. The app's TypeScript and JSX go through Sucrase with
// the development JSX runtime, so elements carry their file below the app
// and their line. Changes to any bundled source file rebuild the bundle.

const sourceFile = /\.[cm]?[jt]sx?$/
const nodeModules = `${sep}node_modules${sep}`

/** The nearest directory with a package.json: the app the file belongs to. */
function appRoot(file: string): string {
    for (let dir = dirname(file); ;) {
        if (existsSync(join(dir, 'package.json'))) return dir
        const parent = dirname(dir)
        if (parent === dir) return dirname(file)
        dir = parent
    }
}

function labelOf(root: string, file: string): string {
    return relative(root, file).replaceAll('\\', '/')
}

/** TypeScript for `.ts`/`.tsx`; JSX for `.tsx`, `.jsx` and plain JavaScript. */
function transformsFor(file: string): Transform[] {
    const extension = extname(file)
    const typescript = /^\.[cm]?tsx?$/.test(extension)
    const jsx = extension.endsWith('x') || !typescript
    return [
        ...(typescript ? (['typescript'] as const) : []),
        ...(jsx ? (['jsx'] as const) : []),
    ]
}

function loaderFor(file: string): 'ts' | 'tsx' | 'js' | 'jsx' {
    const extension = extname(file).replace(/^\.[cm]?/, '')
    return extension === 'ts' || extension === 'tsx' || extension === 'jsx'
        ? extension
        : 'js'
}

/** Sucrase's `loc` (lines and columns from 1) of a syntax error. */
function locOf(error: unknown): { line?: number; column?: number } {
    const loc: unknown =
        typeof error === 'object' && error !== null
            ? Reflect.get(error, 'loc')
            : undefined
    if (typeof loc !== 'object' || loc === null) return {}
    const line: unknown = Reflect.get(loc, 'line')
    const column: unknown = Reflect.get(loc, 'column')
    return {
        ...(typeof line === 'number' ? { line } : {}),
        ...(typeof column === 'number' ? { column } : {}),
    }
}

interface Built {
    readonly build: AppFileBuild
    readonly artifacts: ReadonlyMap<string, BuildArtifact>
    /** Bundled source files by their label. */
    readonly sources: ReadonlyMap<string, string>
}

interface Entry {
    readonly summary: { id: string; file: string; version: number }
    readonly path: string
    readonly root: string
    latest?: Promise<Built>
    /**
     * The latest build and the one before it by version: the page may
     * still load the previous build's module while the next one runs.
     */
    readonly builds: Map<number, Promise<Built>>
    sources: ReadonlyMap<string, string>
    watchers: Map<string, FSWatcher>
    timer?: ReturnType<typeof setTimeout>
    building: boolean
    pending: boolean
}

function plugin(
    root: string,
    sources: Map<string, string>,
    errors: AppFileError[],
): BunPlugin {
    return {
        name: 'rentnerpdf-playground-app-files',
        setup(build) {
            build.onLoad({ filter: sourceFile }, async ({ path }) => {
                const code = await readFile(path, 'utf8')
                if (path.includes(nodeModules)) {
                    return { contents: code, loader: loaderFor(path) }
                }
                const file = labelOf(root, path)
                sources.set(file, path)
                try {
                    return {
                        contents: transform(code, {
                            transforms: transformsFor(path),
                            jsxRuntime: 'automatic',
                            jsxImportSource: '@rentnerkev/pdf',
                            production: false,
                            disableESTransforms: true,
                            filePath: file,
                        }).code,
                        loader: 'js',
                    }
                } catch (error) {
                    const message =
                        error instanceof Error ? error.message : String(error)
                    errors.push({
                        message: message
                            .replace(/^Error transforming [^:]*: /, '')
                            .replace(/ \(\d+:\d+\)$/, ''),
                        file,
                        ...locOf(error),
                    })
                    throw error
                }
            })
        },
    }
}

/** A failed build's messages, located in the app's files. */
function buildErrors(
    root: string,
    logs: readonly BuildMessageLike[],
): AppFileError[] {
    return logs.map(({ message, position }) => ({
        message: typeof message === 'string' ? message : String(message),
        ...(typeof position?.file === 'string' && position.file !== ''
            ? { file: labelOf(root, position.file) }
            : {}),
        ...(typeof position?.line === 'number' && position.line > 0
            ? { line: position.line }
            : {}),
        ...(typeof position?.column === 'number' && position.line !== 0
            ? { column: position.column }
            : {}),
    }))
}

async function bundle(entry: Entry): Promise<Built> {
    const { summary, path, root } = entry
    const sources = new Map<string, string>()
    const errors: AppFileError[] = []
    const base = `/api/app-files/${summary.id}/${summary.version}/`
    const result = await Bun.build({
        entrypoints: [path],
        target: 'browser',
        format: 'esm',
        splitting: false,
        external: ['@rentnerkev/pdf', '@rentnerkev/pdf/*'],
        naming: { entry: 'module.[ext]', asset: '[name]-[hash].[ext]' },
        publicPath: base,
        define: { 'process.env.NODE_ENV': '"development"' },
        plugins: [plugin(root, sources, errors)],
        throw: false,
    })
    const { id, file, version } = summary
    const files = [...sources.keys()].toSorted()
    if (!result.success) {
        return {
            build: {
                id,
                file,
                version,
                files,
                ok: false,
                errors:
                    errors.length > 0 ? errors : buildErrors(root, result.logs),
            },
            artifacts: new Map(),
            sources,
        }
    }
    const artifacts = new Map(
        result.outputs.map((output) => [
            output.path.replace(/^\.\//, ''),
            output,
        ]),
    )
    return {
        build: {
            id,
            file,
            version,
            files,
            ok: true,
            module: `${base}module.js`,
        },
        artifacts,
        sources,
    }
}

/** URL-safe, unique ids: `src/pdf/invoice.tsx` becomes `src-pdf-invoice-tsx`. */
function idsFor(labels: readonly string[]): string[] {
    const used = new Set<string>()
    return labels.map((label) => {
        const base =
            label
                .toLowerCase()
                .replaceAll(/[^a-z0-9]+/g, '-')
                .replaceAll(/^-+|-+$/g, '') || 'document'
        let id = base
        for (let count = 2; used.has(id); count += 1) id = `${base}-${count}`
        used.add(id)
        return id
    })
}

/**
 * Builds the app files and rebuilds one when a source file of its bundle
 * changes (`delayMs` after the last change, default 100 ms); `onChange`
 * hears about every new build.
 */
export function createAppFiles({
    files,
    onChange,
    delayMs = 100,
}: AppFilesOptions): AppFiles {
    const paths = files.map((file) => resolve(file))
    for (const path of paths) {
        if (!existsSync(path)) throw new Error(`--file ${path} does not exist`)
    }
    const roots = paths.map(appRoot)
    const labels = paths.map((path, index) => labelOf(roots[index] ?? '', path))
    const ids = idsFor(labels)
    const entries = new Map<string, Entry>(
        paths.map((path, index) => {
            const id = ids[index] ?? ''
            return [
                id,
                {
                    summary: { id, file: labels[index] ?? '', version: 0 },
                    path,
                    root: roots[index] ?? '',
                    builds: new Map(),
                    sources: new Map(),
                    watchers: new Map(),
                    building: false,
                    pending: false,
                },
            ]
        }),
    )

    function watchSources(entry: Entry): void {
        const dirs = new Set(
            [entry.path, ...entry.sources.values()].map((path) =>
                dirname(path),
            ),
        )
        for (const [dir, watcher] of entry.watchers) {
            if (dirs.has(dir)) continue
            watcher.close()
            entry.watchers.delete(dir)
        }
        for (const dir of dirs) {
            if (entry.watchers.has(dir)) continue
            const watcher = watch(dir, (_event, name) => {
                if (name === null) return
                const changed = join(dir, name)
                const known =
                    changed === entry.path ||
                    [...entry.sources.values()].includes(changed)
                if (known) schedule(entry)
            })
            watcher.on('error', () => undefined)
            entry.watchers.set(dir, watcher)
        }
    }

    function rebuild(entry: Entry): Promise<Built> {
        entry.summary.version += 1
        const { version } = entry.summary
        const latest = bundle(entry).then((built) => {
            entry.sources = built.sources
            watchSources(entry)
            return built
        })
        entry.latest = latest
        entry.builds.set(version, latest)
        entry.builds.delete(version - 2)
        return latest
    }

    async function run(entry: Entry): Promise<void> {
        if (entry.building) {
            entry.pending = true
            return
        }
        entry.building = true
        try {
            const built = await rebuild(entry)
            onChange?.(entry.summary.id, built.build.version)
        } finally {
            entry.building = false
            if (entry.pending) {
                entry.pending = false
                schedule(entry)
            }
        }
    }

    function schedule(entry: Entry): void {
        clearTimeout(entry.timer)
        entry.timer = setTimeout(() => void run(entry), delayMs)
    }

    function latestBuild(entry: Entry): Promise<Built> {
        return entry.latest ?? rebuild(entry)
    }

    for (const entry of entries.values()) void latestBuild(entry)

    return {
        list: (): AppFileSummary[] =>
            [...entries.values()].map(({ summary: { id, file, version } }) => ({
                id,
                file,
                version,
            })),
        build: async (id) => {
            const entry = entries.get(id)
            return entry === undefined
                ? undefined
                : (await latestBuild(entry)).build
        },
        artifact: async (id, version, name) => {
            const entry = entries.get(id)
            if (entry === undefined) return undefined
            const built = await (entry.builds.get(version) ??
                latestBuild(entry))
            return built.build.version === version
                ? built.artifacts.get(name)
                : undefined
        },
        sourcePath: async (id, file) => {
            const entry = entries.get(id)
            if (entry === undefined) return undefined
            return (await latestBuild(entry)).sources.get(file)
        },
        close: () => {
            for (const entry of entries.values()) {
                clearTimeout(entry.timer)
                for (const watcher of entry.watchers.values()) watcher.close()
                entry.watchers.clear()
            }
        },
    }
}
