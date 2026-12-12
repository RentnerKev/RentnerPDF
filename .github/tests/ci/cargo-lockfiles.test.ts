import { expect, test } from 'bun:test'
import { execFileSync, spawnSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import {
    appendFileSync,
    mkdirSync,
    mkdtempSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { basename, dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'

const workspaces = ['core', 'tools/fuzz', 'tools/text-oracle']
const metadata = ['metadata', '--format-version', '1', '--offline', '--locked']
const script = fileURLToPath(
    new URL('../../scripts/ci/cargo-lockfiles.ts', import.meta.url),
)

function fixtureFile(path: string, contents: string): void {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, contents)
}

function registryCrate(
    root: string,
    name: string,
    version: string,
    dependency?: string,
): void {
    const directory = join(root, 'crates', `${name}-${version}`)
    const dependencies = dependency
        ? `[dependencies]\n${dependency} = "1"\n`
        : ''
    fixtureFile(
        join(directory, 'Cargo.toml'),
        `[package]\nname = "${name}"\nversion = "${version}"\nedition = "2021"\n${dependencies}`,
    )
    fixtureFile(join(directory, 'src/lib.rs'), '')
    const registry = join(root, 'registry')
    const index = join(registry, 'index', 'fi', 'xt', name)
    mkdirSync(dirname(index), { recursive: true })
    const archive = join(registry, `${name}-${version}.crate`)
    execFileSync('tar', [
        '-czf',
        archive,
        '-C',
        dirname(directory),
        basename(directory),
    ])
    appendFileSync(
        index,
        `${JSON.stringify({
            name,
            vers: version,
            cksum: createHash('sha256')
                .update(readFileSync(archive))
                .digest('hex'),
            features: {},
            yanked: false,
            deps: dependency
                ? [
                      {
                          name: dependency,
                          req: '^1',
                          features: [],
                          optional: false,
                          default_features: true,
                          kind: 'normal',
                      },
                  ]
                : [],
        })}\n`,
    )
}

function fixtureWorkspace(
    root: string,
    path: string,
    name: string,
    dependencies: string,
): void {
    fixtureFile(
        join(root, path, 'Cargo.toml'),
        `[workspace]\nresolver = "2"\n[package]\nname = "${name}"\nversion = "0.1.0"\nedition = "2021"\n[dependencies]\n${dependencies}`,
    )
    fixtureFile(join(root, path, 'src/lib.rs'), '')
}

function cargo(root: string, workspace: string, ...args: string[]): void {
    execFileSync('cargo', args, {
        cwd: join(root, workspace),
        env: fixtureEnv(root),
        stdio: 'pipe',
    })
}

function fixtureEnv(root: string): NodeJS.ProcessEnv {
    return { ...process.env, CARGO_HOME: join(root, 'cargo-home') }
}

function git(root: string, ...args: string[]): string {
    return execFileSync('git', args, { cwd: root, encoding: 'utf8' }).trim()
}

function commit(root: string, message: string): string {
    git(root, 'add', '--', 'core', 'tools')
    git(
        root,
        '-c',
        'user.name=Cargo fixture',
        '-c',
        'user.email=cargo-fixture@example.invalid',
        '-c',
        'commit.gpgsign=false',
        '-c',
        `core.hooksPath=${join(root, 'no-hooks')}`,
        'commit',
        '-qm',
        message,
    )
    return git(root, 'rev-parse', 'HEAD')
}

function sync(root: string, base: string, ...args: string[]) {
    return spawnSync(
        process.execPath,
        ['--no-env-file', script, base, ...args],
        {
            cwd: root,
            env: fixtureEnv(root),
            encoding: 'utf8',
        },
    )
}

function lock(root: string, workspace: string): string {
    return readFileSync(join(root, workspace, 'Cargo.lock'), 'utf8')
}

test('replays manifest and lock-only updates while preserving independent Cargo constraints', () => {
    const root = mkdtempSync(join(tmpdir(), 'rentnerpdf-cargo-lockfiles-'))
    try {
        git(root, 'init', '-q')
        git(root, 'config', 'core.autocrlf', 'false')
        fixtureFile(
            join(root, '.git/info/exclude'),
            '/.cargo/\n/cargo-home/\n/crates/\n/registry/\n',
        )
        fixtureFile(
            join(root, '.cargo/config.toml'),
            `
[source.crates-io]
replace-with = "fixture"
[source.fixture]
local-registry = "registry"
[net]
offline = true
`,
        )
        registryCrate(root, 'fixture-api', '0.14.0')
        registryCrate(root, 'fixture-child', '1.0.0')
        registryCrate(root, 'fixture-tool', '1.0.0')
        registryCrate(root, 'fixture-wrapper', '1.0.0', 'fixture-child')
        fixtureWorkspace(
            root,
            'core',
            'fixture-core',
            'fixture-api = "0.14"\nfixture-wrapper = "1"\n',
        )
        fixtureWorkspace(
            root,
            'tools/fuzz',
            'fixture-fuzz',
            'fixture-core = { path = "../../core" }\nfixture-tool = "1"\n',
        )
        fixtureWorkspace(
            root,
            'tools/text-oracle',
            'fixture-oracle',
            'fixture-core = { path = "../../core" }\nfixture-child = "=1.0.0"\n',
        )

        for (const workspace of workspaces)
            cargo(root, workspace, 'generate-lockfile')
        const base = commit(root, 'test: lock the initial graphs')
        registryCrate(root, 'fixture-api', '0.15.0')
        registryCrate(root, 'fixture-child', '1.0.1')
        registryCrate(root, 'fixture-tool', '1.1.0')
        fixtureWorkspace(
            root,
            'core',
            'fixture-core',
            'fixture-api = "0.15"\nfixture-wrapper = "1"\n',
        )
        cargo(
            root,
            'core',
            'update',
            '-p',
            'fixture-api',
            '--precise',
            '0.15.0',
        )
        cargo(
            root,
            'core',
            'update',
            '-p',
            'fixture-child',
            '--precise',
            '1.0.1',
        )
        const product = lock(root, 'core')
        expect(product).toContain('name = "fixture-api"\nversion = "0.15.0"')
        commit(root, 'deps: update the product graph')
        registryCrate(root, 'fixture-api', '0.15.1')
        for (const workspace of workspaces.slice(1)) {
            const stale = spawnSync('cargo', metadata, {
                cwd: join(root, workspace),
                env: fixtureEnv(root),
                encoding: 'utf8',
            })
            expect(stale.stderr).toContain('cannot update the lock file')
        }

        const stale = sync(root, base, '--check')
        expect(stale.stderr).toContain(
            'Synchronize tools/fuzz/Cargo.lock and tools/text-oracle/Cargo.lock',
        )
        expect(git(root, 'status', '--porcelain')).toBe('')

        const result = sync(root, base)
        expect(result.stderr).toBe('')
        expect(result.status).toBe(0)
        expect(git(root, 'diff', '--name-only').split('\n')).toEqual([
            'tools/fuzz/Cargo.lock',
            'tools/text-oracle/Cargo.lock',
        ])

        for (const workspace of workspaces) cargo(root, workspace, ...metadata)
        expect(lock(root, 'core')).toBe(product)
        const fuzz = lock(root, 'tools/fuzz')
        const oracle = lock(root, 'tools/text-oracle')
        expect(fuzz).toContain('name = "fixture-api"\nversion = "0.15.0"')
        expect(oracle).toContain('name = "fixture-api"\nversion = "0.15.0"')
        expect(fuzz).toContain('name = "fixture-child"\nversion = "1.0.1"')
        expect(oracle).toContain('name = "fixture-child"\nversion = "1.0.0"')
        expect(fuzz).toContain('name = "fixture-tool"\nversion = "1.0.0"')

        commit(root, 'chore: sync dependent Cargo lockfiles')
        const repeat = sync(root, base, '--check')
        expect(repeat.stderr).toBe('')
        expect(repeat.status).toBe(0)
        expect(lock(root, 'tools/fuzz')).toBe(fuzz)
        expect(lock(root, 'tools/text-oracle')).toBe(oracle)
    } finally {
        rmSync(root, { recursive: true, force: true })
    }
}, 120_000)
