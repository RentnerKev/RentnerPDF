import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { wasmTarget } from '../../../scripts/engine-inputs.ts'
import productionAllowlist from '../../production-dependencies.json' with { type: 'json' }
import { isMain, isRecord, parseJson } from '../lib/runtime.ts'
import { nativeTargets } from '../release/packages.ts'

interface WorkspacePackage {
    name: string
    version: string
    manifest_path: string
}

interface CargoGraph {
    name: string
    package: string
    target: string
    features: string[]
}

type CargoAllowlist = Readonly<
    Record<string, string | { allFeaturesOnly: string }>
>

function isWorkspace(
    value: unknown,
): value is { packages: WorkspacePackage[] } {
    return (
        isRecord(value) &&
        Array.isArray(value.packages) &&
        value.packages.every(
            (entry: unknown) =>
                isRecord(entry) &&
                typeof entry.name === 'string' &&
                typeof entry.version === 'string' &&
                typeof entry.manifest_path === 'string',
        )
    )
}

function cargo(core: string, args: string[]): string {
    return execFileSync('cargo', [...args, '--locked', '--color', 'never'], {
        cwd: core,
        encoding: 'utf8',
        maxBuffer: 10_000_000,
        stdio: ['ignore', 'pipe', 'inherit'],
    })
}

function cargoGraphs(workspace: WorkspacePackage[]): CargoGraph[] {
    const graphs: CargoGraph[] = nativeTargets.map(({ triple }) => ({
        name: `Native ${triple}`,
        package: 'rentnerpdf',
        target: triple,
        features: ['--features', 'letterhead-redraw'],
    }))
    graphs.push(
        {
            name: 'WASM engine',
            package: 'rentnerpdf',
            target: wasmTarget,
            features: [],
        },
        {
            name: 'Engine with all features',
            package: 'rentnerpdf',
            target: 'all',
            features: ['--all-features'],
        },
    )
    // Issue #239 adds this workspace package when the viewer ships.
    if (workspace.some(({ name }) => name === 'rentnerpdf-viewer')) {
        graphs.push({
            name: 'WASM viewer',
            package: 'rentnerpdf-viewer',
            target: wasmTarget,
            features: [],
        })
    }
    return graphs
}

function allowanceKey(name: string, version: string, source?: string): string {
    const [major, minor, patch] = version.split(/[.+-]/)
    let series = major ?? version
    if (major === '0') series = minor === '0' ? `0.0.${patch}` : `0.${minor}`
    return `${name}@${series}${source ? ` (${source})` : ''}`
}

function externalCrates(
    tree: string,
    workspace: Set<string>,
): { key: string; path: string }[] {
    const dependencies: { key: string; path: string }[] = []
    const path: string[] = []
    const seen = new Set<string>()
    for (const row of tree.trimEnd().split(/\r?\n/)) {
        const line = row.replace(/ \(\*\)$/, '').replace(/ \(proc-macro\)$/, '')
        const match =
            /^(\d+)\|((\S+) v(\d+\.\d+\.\d+(?:[+-]\S+)?)(?: \((.+)\))?)$/.exec(
                line,
            )
        const [, depthText, id, name, version, source] = match ?? []
        const depth = Number(depthText)
        if (!id || !name || !version || depth > path.length)
            throw new Error(`Unexpected cargo tree row ${row}`)

        path.length = depth
        const local = workspace.has(id)
        path.push(local ? `${name} v${version}` : id)
        if (local || seen.has(id)) continue
        seen.add(id)
        dependencies.push({
            key: allowanceKey(name, version, source),
            path: path.join(' -> '),
        })
    }
    return dependencies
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

export function checkProductionDependencies(
    root: string,
    allowlist: CargoAllowlist = productionAllowlist,
): number {
    const manifest: unknown = JSON.parse(
        readFileSync(join(root, 'package.json'), 'utf8'),
    )
    const violations = npmViolations(manifest)
    const core = join(root, 'core')
    const workspace = parseJson(
        cargo(core, ['metadata', '--format-version', '1', '--no-deps']),
        isWorkspace,
    ).packages
    // Cargo prints the manifest's directory for path packages. Comparing it
    // along with the name and version keeps other sources outside the workspace.
    const members = new Set(
        workspace.map(
            ({ name, version, manifest_path }) =>
                `${name} v${version} (${dirname(manifest_path)})`,
        ),
    )
    const graphs = cargoGraphs(workspace)
    const used = new Set<string>()
    for (const graph of graphs) {
        const tree = cargo(core, [
            'tree',
            '-p',
            graph.package,
            '-e',
            'normal,build',
            '--target',
            graph.target,
            '--prefix',
            'depth',
            '--format',
            '|{p}',
            ...graph.features,
        ])
        for (const { key, path } of externalCrates(tree, members)) {
            const entry = allowlist[key]
            const reason =
                typeof entry === 'string'
                    ? entry
                    : graph.features.includes('--all-features')
                      ? entry?.allFeaturesOnly
                      : undefined
            if (reason?.trim()) used.add(key)
            else violations.push(`${graph.name} — ${path}`)
        }
    }
    for (const key of Object.keys(allowlist)) {
        if (!used.has(key))
            violations.push(`Remove unused Cargo allowance ${key}`)
    }
    if (violations.length)
        throw new Error(
            `Production dependency check failed\n${violations.join('\n')}`,
        )
    return graphs.length
}

if (isMain(import.meta.url)) {
    const graphs = checkProductionDependencies(process.cwd())
    console.log(`Checked ${graphs} production Cargo graphs and package.json`)
}
