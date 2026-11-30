import { readFileSync } from 'node:fs'
import { rm } from 'node:fs/promises'
import path from 'node:path'

/**
 * Bundles the checks and the benchmark child for Node.js (Node cannot run
 * TSX directly). React 19.0.0 comes from the `react-19-0`/`react-dom-19-0`
 * aliases: react-dom refuses to run with a different `react` version, so the
 * whole graph is redirected at bundle time instead of at run time.
 */
export const spikeRoot = path.resolve(import.meta.dir, '..')

export interface Variant {
    readonly name: string
    readonly nodeEnv: 'production' | 'development'
    readonly alias?: Readonly<Record<string, string>>
}

export const variants: readonly Variant[] = [
    { name: 'react-latest', nodeEnv: 'production' },
    {
        name: 'react-19.0.0',
        nodeEnv: 'production',
        alias: { react: 'react-19-0', 'react-dom': 'react-dom-19-0' },
    },
    { name: 'react-latest-dev', nodeEnv: 'development' },
]

const entries = ['src/checks/main.ts', 'src/bench/child.ts']

export function bundlePath(variant: string, entry: 'checks' | 'bench'): string {
    return path.join(
        spikeRoot,
        'dist',
        variant,
        entry === 'checks' ? 'checks/main.js' : 'bench/child.js',
    )
}

export function installedVersion(pkg: string): string {
    const manifest = path.join(spikeRoot, 'node_modules', pkg, 'package.json')
    return (JSON.parse(readFileSync(manifest, 'utf8')) as { version: string })
        .version
}

function aliasPlugin(alias: Readonly<Record<string, string>>): Bun.BunPlugin {
    return {
        name: 'react-version-alias',
        setup(build) {
            build.onResolve({ filter: /^react(-dom)?(\/.*)?$/ }, (args) => {
                const match = /^(react-dom|react)(\/.*)?$/.exec(args.path)
                const target = match ? alias[match[1] as string] : undefined
                if (!match || !target) return undefined
                return {
                    path: Bun.resolveSync(target + (match[2] ?? ''), spikeRoot),
                }
            })
        },
    }
}

export async function buildBundles(): Promise<void> {
    await rm(path.join(spikeRoot, 'dist'), { recursive: true, force: true })
    const builds = variants.map(async (variant) => {
        const result = await Bun.build({
            entrypoints: entries.map((entry) => path.join(spikeRoot, entry)),
            root: path.join(spikeRoot, 'src'),
            outdir: path.join(spikeRoot, 'dist', variant.name),
            target: 'node',
            format: 'esm',
            define: { 'process.env.NODE_ENV': JSON.stringify(variant.nodeEnv) },
            plugins: variant.alias ? [aliasPlugin(variant.alias)] : [],
        })
        if (!result.success) {
            throw new AggregateError(
                result.logs,
                `bundle ${variant.name} failed`,
            )
        }
    })
    await Promise.all(builds)
}

if (import.meta.main) {
    await buildBundles()
    console.log(
        `Bundled ${variants.map((variant) => variant.name).join(', ')} into dist/`,
    )
}
