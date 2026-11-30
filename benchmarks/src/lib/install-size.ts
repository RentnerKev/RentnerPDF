import { existsSync } from 'node:fs'
import { lstat, readdir, readFile, realpath } from 'node:fs/promises'
import { basename, dirname, join } from 'node:path'

export interface InstallSize {
    readonly bytes: number
    readonly packages: number
    readonly version: string
}

const isRecord = (value: unknown): value is Record<string, unknown> =>
    typeof value === 'object' && value !== null && !Array.isArray(value)

interface Manifest {
    readonly version: string
    readonly dependencies: readonly string[]
}

const readManifest = async (dir: string): Promise<Manifest> => {
    const json: unknown = JSON.parse(
        await readFile(join(dir, 'package.json'), 'utf8'),
    )
    if (!isRecord(json)) throw new Error(`invalid package.json in ${dir}`)
    const names = (field: unknown): string[] =>
        isRecord(field) ? Object.keys(field) : []
    return {
        version: typeof json.version === 'string' ? json.version : 'unknown',
        dependencies: [
            ...names(json.dependencies),
            ...names(json.optionalDependencies),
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

const directorySize = async (dir: string): Promise<number> => {
    const entries = await readdir(dir, { withFileTypes: true })
    const sizes = await Promise.all(
        entries
            .filter(
                (entry) =>
                    entry.name !== 'node_modules' && !entry.isSymbolicLink(),
            )
            .map(async (entry) => {
                const path = join(dir, entry.name)
                return entry.isDirectory()
                    ? directorySize(path)
                    : (await lstat(path)).size
            }),
    )
    return sizes.reduce((sum, size) => sum + size, 0)
}

/**
 * Installed size of a package and its production dependency closure, counted
 * once per real directory (works with hoisted and isolated linkers).
 */
export const installSize = async (
    from: string,
    packageName: string,
): Promise<InstallSize> => {
    const root = await resolvePackageDir(from, packageName)
    if (!root) throw new Error(`${packageName} is not installed`)
    const seen = new Set<string>([root])
    let level = [root]
    let bytes = 0
    while (level.length > 0) {
        const current = level
        // oxlint-disable-next-line no-await-in-loop -- each level depends on the manifests of the previous one
        const visited = await Promise.all(
            current.map(async (dir) => {
                const [size, manifest] = await Promise.all([
                    directorySize(dir),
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
