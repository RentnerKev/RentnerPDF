import {
    cpSync,
    mkdtempSync,
    readFileSync,
    realpathSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join, relative } from 'node:path'
import { run } from '../../../.github/scripts/lib/process.ts'
import { isRecord, parseJson } from '../../../.github/scripts/lib/runtime.ts'
import { validPackageIndex } from '../../../.github/scripts/release/packages.ts'
import { npmRelay, startLocalRegistry } from './local-registry.ts'

// The staged npm packages of a consumer check (D-23): a local registry
// that serves them, a private Bun install cache, and temporary copies of
// the committed fixtures in `tests/e2e/fixtures` that install their lockfile
// frozen and add the staged `@rentnerkev/pdf` from that registry.

/** A file's text, or `undefined` when it does not exist (one read, no check first). */
export function readOptional(path: string): string | undefined {
    try {
        return readFileSync(path, 'utf8')
    } catch (error) {
        if (isRecord(error) && error.code === 'ENOENT') return undefined
        throw error
    }
}

/** Routes the `@rentnerkev` scope of a Bun project to the local registry. */
export function scopedBunfig(existing: string, registry: string): string {
    if (/^\[install\.scopes\]/m.test(existing))
        throw new Error('bunfig.toml already has [install.scopes]')
    const separator = existing === '' || existing.endsWith('\n') ? '' : '\n'
    return `${existing}${separator}\n[install.scopes]\nrentnerkev = "${registry}/"\n`
}

/** Routes the scope of the Bun project in `project`; returns how to undo it. */
export function routeScope(project: string, registry: string): () => void {
    const path = join(project, 'bunfig.toml')
    const existing = readOptional(path)
    writeFileSync(path, scopedBunfig(existing ?? '', registry))
    return () =>
        existing === undefined
            ? rmSync(path, { force: true })
            : writeFileSync(path, existing)
}

export interface StagedPackages {
    /** The local registry's URL. */
    readonly registry: string
    /** The staged version of `@rentnerkev/pdf`. */
    readonly version: string
    /** The environment for installs: the private Bun cache and `env`. */
    readonly env: NodeJS.ProcessEnv
    /** Stops the registry and removes the cache. */
    close(): Promise<void>
}

interface StageOptions {
    /** Relay the metadata of other packages of the scope to npm. */
    readonly relayNpm?: boolean
    readonly env?: Readonly<Record<string, string>>
}

/** Serves the packages of `index` (packages/index.json) from a local registry. */
export async function stagePackages(
    index: string,
    { relayNpm = false, env = {} }: StageOptions = {},
): Promise<StagedPackages> {
    const entries = parseJson(readFileSync(index, 'utf8'), validPackageIndex)
    const main = entries.find((entry) => entry.name === '@rentnerkev/pdf')
    if (!main) throw new Error('@rentnerkev/pdf is not staged')
    const registry = await startLocalRegistry(
        entries,
        join(dirname(index), 'tarballs'),
        relayNpm ? npmRelay : undefined,
    )
    // A private install cache keeps a rebuilt version separate from older runs.
    const cache = mkdtempSync(join(tmpdir(), 'rentnerpdf-bun-cache-'))
    return {
        registry: registry.url,
        version: main.version,
        env: { ...process.env, ...env, BUN_INSTALL_CACHE_DIR: cache },
        close: async () => {
            await registry.close()
            rmSync(cache, { recursive: true, force: true })
        },
    }
}

/**
 * Copies the committed fixture in `fixture` into a temporary directory
 * (without its `node_modules` and the `generated` paths), installs its
 * lockfile frozen and adds the staged `@rentnerkev/pdf` from the registry.
 * Returns the copy's path; the caller removes it.
 */
export async function installFixture(
    fixture: string,
    staged: StagedPackages,
    generated: readonly string[] = [],
): Promise<string> {
    // The long path: Vite's dev server does not match Windows 8.3 names.
    const project = realpathSync.native(
        mkdtempSync(join(tmpdir(), `rentnerpdf-${basename(fixture)}-`)),
    )
    try {
        const skipped = new Set(['node_modules', ...generated])
        cpSync(fixture, project, {
            recursive: true,
            filter: (source) => !skipped.has(relative(fixture, source)),
        })
        await run(
            'bun',
            ['install', '--frozen-lockfile', '--ignore-scripts'],
            project,
            staged.env,
        )
        routeScope(project, staged.registry)
        // Only the staged package is resolved dynamically in this copy.
        await run(
            'bun',
            [
                'add',
                '--exact',
                '--ignore-scripts',
                `@rentnerkev/pdf@${staged.version}`,
            ],
            project,
            staged.env,
        )
        return project
    } catch (error) {
        rmSync(project, { recursive: true, force: true })
        throw error
    }
}
