import { TOML } from 'bun'
import { spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { command, isMain, isRecord } from '../lib/runtime.ts'

const productLock = 'core/Cargo.lock'
const dependentWorkspaces = ['tools/fuzz', 'tools/text-oracle'] as const

interface LockedPackage {
    name: string
    version: string
    source?: string
}

interface RegistryUpdate {
    before?: LockedPackage
    after: LockedPackage
}

function isLockedPackage(value: unknown): value is LockedPackage {
    return (
        isRecord(value) &&
        typeof value.name === 'string' &&
        typeof value.version === 'string' &&
        (value.source === undefined || typeof value.source === 'string')
    )
}

function packages(lockfile: string): LockedPackage[] {
    const data: unknown = TOML.parse(lockfile)
    if (
        !isRecord(data) ||
        !Array.isArray(data.package) ||
        !data.package.every(isLockedPackage)
    ) {
        throw new Error('Invalid Cargo.lock package list')
    }
    return data.package
}

function sameCrate(left: LockedPackage, right: LockedPackage): boolean {
    return left.name === right.name && left.source === right.source
}

function samePackage(left: LockedPackage, right: LockedPackage): boolean {
    return sameCrate(left, right) && left.version === right.version
}

function releaseLine(version: string): string {
    const [major, minor, patch] = version.split(/[.+-]/)
    if (major !== '0') return major ?? version
    return minor === '0' ? `0.0.${patch}` : `0.${minor}`
}

function registryUpdates(
    baseLockfile: string,
    updatedLockfile: string,
): RegistryUpdate[] {
    const previous = packages(baseLockfile)
    const current = packages(updatedLockfile)
    const added = current.filter(
        (entry) =>
            entry.source?.startsWith('registry+') &&
            !previous.some((candidate) => samePackage(candidate, entry)),
    )
    const removed = previous.filter(
        (entry) => !current.some((candidate) => samePackage(candidate, entry)),
    )

    return added.map((entry) => {
        // A manifest bump can move a crate to a new semver line. Only pair
        // those versions when the crate had one resolution in each graph.
        const before =
            current.filter((candidate) => sameCrate(candidate, entry))
                .length === 1 &&
            previous.filter((candidate) => sameCrate(candidate, entry))
                .length === 1
                ? removed.find((candidate) => sameCrate(candidate, entry))
                : undefined
        return { before, after: entry }
    })
}

function cargo(
    product: string,
    workspace: string,
    args: string[],
    allowConflict = false,
): boolean {
    const { error, status, stderr } = spawnSync(
        'cargo',
        [
            ...args,
            '--manifest-path',
            resolve(workspace, 'Cargo.toml'),
            '--color',
            'never',
        ],
        {
            cwd: product,
            encoding: 'utf8',
            stdio: ['ignore', 'ignore', 'pipe'],
        },
    )
    if (error) throw error
    if (status === 0) return true
    if (
        allowConflict &&
        /^error: failed to select a version for /m.test(stderr)
    )
        return false
    throw new Error(`cargo ${args.join(' ')} failed in ${workspace}\n${stderr}`)
}

function replayRegistryUpdates(
    product: string,
    workspace: string,
    updates: RegistryUpdate[],
): void {
    const lockfile = resolve(workspace, 'Cargo.lock')
    let pending = updates
    while (pending.length > 0) {
        const deferred = pending.filter(({ before, after }) => {
            const locked = packages(readFileSync(lockfile, 'utf8'))
            if (locked.some((entry) => samePackage(entry, after))) return false
            const target =
                locked.find(
                    (entry) =>
                        sameCrate(entry, after) &&
                        releaseLine(entry.version) ===
                            releaseLine(after.version),
                ) ??
                (before && locked.find((entry) => samePackage(entry, before)))
            if (!target) return false

            return !cargo(
                product,
                workspace,
                [
                    'update',
                    '--package',
                    `${target.source}#${target.name}@${target.version}`,
                    '--precise',
                    after.version,
                ],
                true,
            )
        })
        if (deferred.length === pending.length) {
            for (const { after } of deferred) {
                console.log(
                    `Keeping ${workspace}'s resolution for ${after.name}: Cargo rejected ${after.version}`,
                )
            }
            break
        }
        pending = deferred
    }
}

export function syncCargoLockfiles(
    root: string,
    baseLockfile: string,
    checkOnly = false,
): void {
    const product = resolve(root, 'core')
    const updates = registryUpdates(
        baseLockfile,
        readFileSync(resolve(root, productLock), 'utf8'),
    )
    const workspaces = dependentWorkspaces.map((directory) => {
        const workspace = resolve(root, directory)
        const lockfile = resolve(workspace, 'Cargo.lock')
        return {
            directory,
            workspace,
            lockfile,
            original: readFileSync(lockfile),
        }
    })

    const lockedMetadata = ['metadata', '--format-version', '1', '--locked']
    cargo(product, product, lockedMetadata)
    try {
        for (const { workspace } of workspaces) {
            // Keep the existing graph while Cargo resolves changed manifest requirements.
            cargo(product, workspace, ['update', '--workspace'])
            // A lock-only update leaves those requirements unchanged, so replay its versions too.
            replayRegistryUpdates(product, workspace, updates)
            cargo(product, workspace, lockedMetadata)
        }
        if (checkOnly) {
            const stale = workspaces.filter(
                ({ lockfile, original }) =>
                    !readFileSync(lockfile).equals(original),
            )
            if (stale.length > 0) {
                const paths = stale.map(
                    ({ directory }) => `${directory}/Cargo.lock`,
                )
                throw new Error(
                    `Synchronize ${paths.join(' and ')} before merging`,
                )
            }
        }
    } catch (error) {
        for (const { lockfile, original } of workspaces)
            writeFileSync(lockfile, original)
        throw error
    }
}

function main(): void {
    const [, , base, mode] = process.argv
    if (!base || !/^[a-f0-9]{40}$/.test(base))
        throw new Error('Expected the verified Cargo merge base')
    syncCargoLockfiles(
        process.cwd(),
        command('git', ['show', `${base}:${productLock}`]),
        mode === '--check',
    )
    const allowed = new Set(
        dependentWorkspaces.map((workspace) => `${workspace}/Cargo.lock`),
    )
    const changed = command('git', ['diff', '--name-only', '-z', 'HEAD', '--'])
    const untracked = command('git', [
        'ls-files',
        '--others',
        '--exclude-standard',
        '-z',
    ])
    if (
        untracked ||
        changed.split('\0').some((path) => path && !allowed.has(path))
    ) {
        throw new Error(
            'Cargo synchronization changed files outside the dependent lockfiles',
        )
    }
}

if (isMain(import.meta.url)) main()
