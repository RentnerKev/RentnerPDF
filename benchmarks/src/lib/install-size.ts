import { existsSync } from 'node:fs'
import { readFile, realpath } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'
import { directorySize } from './directory-size.ts'
import { isRecord } from './record.ts'

export interface InstallSize {
    readonly bytes: number
    readonly packages: number
    readonly version: string
}

interface Manifest {
    readonly version: string
    readonly dependencies: readonly string[]
}

const dependencyNames = (field: unknown): string[] =>
    isRecord(field) ? Object.keys(field) : []

const readManifest = async (dir: string): Promise<Manifest> => {
    const json: unknown = JSON.parse(
        await readFile(join(dir, 'package.json'), 'utf8'),
    )
    if (!isRecord(json)) throw new Error(`invalid package.json in ${dir}`)
    return {
        version: typeof json.version === 'string' ? json.version : 'unknown',
        dependencies: [
            ...dependencyNames(json.dependencies),
            ...dependencyNames(json.optionalDependencies),
        ],
    }
}

/** `<ancestor>/node_modules/<name>` for every ancestor, nearest first (Node's lookup order). */
export const lookupCandidates = (from: string, name: string): string[] => {
    const candidates: string[] = []
    for (let dir = from; ; dir = dirname(dir)) {
        if (basename(dir) !== 'node_modules') {
            candidates.push(join(dir, 'node_modules', name))
        }
        if (dirname(dir) === dir) return candidates
    }
}

export const resolvePackageDir = async (
    from: string,
    name: string,
): Promise<string | undefined> => {
    const found = lookupCandidates(from, name).find((candidate) =>
        existsSync(join(candidate, 'package.json')),
    )
    return found === undefined ? undefined : realpath(found)
}

/**
 * Installed size of a package and its production dependency closure, counted
 * once per real directory (works with hoisted and isolated linkers).
 */
export const installSize = async (
    from: string,
    packageName: string,
    requiredPackages: readonly string[] = [],
): Promise<InstallSize> => {
    const root = await resolvePackageDir(from, packageName)
    if (!root) throw new Error(`${packageName} is not installed`)
    const additionalRoots = await Promise.all(
        requiredPackages.map(async (name) => {
            const path = await resolvePackageDir(from, name)
            if (path === undefined) throw new Error(`${name} is not installed`)
            return path
        }),
    )
    const seen = new Set([root, ...additionalRoots])
    let level = [...seen]
    let bytes = 0
    while (level.length > 0) {
        const current = level
        // oxlint-disable-next-line no-await-in-loop -- each level depends on the manifests of the previous one
        const visited = await Promise.all(
            current.map(async (dir) => {
                const [size, manifest] = await Promise.all([
                    directorySize(
                        dir,
                        (_, entry) =>
                            entry.name !== 'node_modules' &&
                            !entry.isSymbolicLink(),
                    ),
                    readManifest(dir),
                ])
                const children = await Promise.all(
                    manifest.dependencies.map((name) =>
                        resolvePackageDir(dir, name),
                    ),
                )
                return { size, children }
            }),
        )
        level = []
        for (const { size, children } of visited) {
            bytes += size
            for (const child of children) {
                if (child && !seen.has(child)) {
                    seen.add(child)
                    level.push(child)
                }
            }
        }
    }
    return {
        bytes,
        packages: seen.size,
        version: (await readManifest(root)).version,
    }
}
