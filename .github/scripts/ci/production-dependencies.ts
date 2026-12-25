import { execFileSync } from 'node:child_process'
import { readFileSync, realpathSync } from 'node:fs'
import { join } from 'node:path'
import { wasmTarget } from '../../../scripts/engine-inputs.ts'
import { isMain, isRecord } from '../lib/runtime.ts'
import { nativeTargets } from '../../../scripts/package-targets.ts'

interface CargoGraph {
    name: string
    target: string
    features: string[]
}

const graphs: CargoGraph[] = [
    ...nativeTargets.map(({ triple }) => ({
        name: `Native ${triple}`,
        target: triple,
        features: ['--features', 'letterhead-redraw,viewer'],
    })),
    { name: 'WASM engine', target: wasmTarget, features: [] },
    {
        name: 'WASM viewer',
        target: wasmTarget,
        features: ['--no-default-features', '--features', 'viewer'],
    },
    {
        name: 'WASM invoice reader',
        target: wasmTarget,
        features: ['--no-default-features'],
    },
    {
        name: 'Engine with all features',
        target: 'all',
        features: ['--all-features'],
    },
]

function cargo(core: string, args: string[]): string {
    return execFileSync('cargo', [...args, '--locked', '--color', 'never'], {
        cwd: core,
        encoding: 'utf8',
        maxBuffer: 10_000_000,
        stdio: ['ignore', 'pipe', 'inherit'],
    })
}

function npmViolations(manifest: unknown): string[] {
    if (!isRecord(manifest)) throw new Error('Invalid root package.json')
    const violations: string[] = []
    for (const field of [
        'dependencies',
        'optionalDependencies',
        'peerDependencies',
    ]) {
        const dependencies = manifest[field]
        if (dependencies === undefined) continue
        if (!isRecord(dependencies)) {
            violations.push(`package.json ${field} must be an object`)
            continue
        }
        for (const name of Object.keys(dependencies)) {
            if (field === 'peerDependencies') {
                const meta = manifest.peerDependenciesMeta
                const peer = isRecord(meta) ? meta[name] : undefined
                if (isRecord(peer) && peer.optional === true) continue
                violations.push(
                    `package.json declares required peer dependency ${name}`,
                )
            } else {
                violations.push(`package.json declares ${name} in ${field}`)
            }
        }
    }
    return violations
}

export function checkProductionDependencies(root: string): number {
    const manifest: unknown = JSON.parse(
        readFileSync(join(root, 'package.json'), 'utf8'),
    )
    const violations = npmViolations(manifest)
    const core = join(root, 'core')
    const metadata: unknown = JSON.parse(
        cargo(core, ['metadata', '--format-version', '1', '--no-deps']),
    )
    if (
        !isRecord(metadata) ||
        !Array.isArray(metadata.packages) ||
        metadata.packages.length !== 1 ||
        !isRecord(metadata.packages[0]) ||
        metadata.packages[0].name !== 'rentnerpdf' ||
        metadata.packages[0].manifest_path !==
            join(realpathSync(core), 'Cargo.toml')
    )
        throw new Error(
            'Expected only the rentnerpdf package at core/Cargo.toml',
        )

    // Any direct normal or build edge, including a local path, fails the gate.
    for (const graph of graphs) {
        const tree = cargo(core, [
            'tree',
            '-e',
            'normal,build',
            '--target',
            graph.target,
            '--prefix',
            'none',
            '--depth',
            '1',
            '--format',
            '{p}',
            ...graph.features,
        ])
        const [engine, ...dependencies] = tree.trimEnd().split(/\r?\n/)
        if (!engine?.startsWith('rentnerpdf v'))
            throw new Error(`Missing rentnerpdf root for ${graph.name}`)
        for (const dependency of dependencies)
            violations.push(`${graph.name} — ${engine} -> ${dependency}`)
    }
    if (violations.length)
        throw new Error(
            `Production dependency check failed\n${violations.join('\n')}`,
        )
    return graphs.length
}

if (isMain(import.meta.url)) {
    const count = checkProductionDependencies(process.cwd())
    console.log(`Checked ${count} production Cargo graphs and package.json`)
}
