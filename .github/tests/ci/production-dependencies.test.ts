import { expect, test } from 'bun:test'
import { execFileSync } from 'node:child_process'
import {
    copyFileSync,
    mkdirSync,
    mkdtempSync,
    realpathSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { dirname, join } from 'node:path'
import { checkProductionDependencies } from '../../scripts/ci/production-dependencies.ts'
import { nativeTargets } from '../../../scripts/package-targets.ts'

function write(path: string, contents: string): void {
    mkdirSync(dirname(path), { recursive: true })
    writeFileSync(path, contents)
}

function writeCrate(path: string, name: string, manifest = ''): void {
    write(
        join(path, 'Cargo.toml'),
        `[package]\nname = "${name}"\nversion = "1.1.0"\nedition = "2024"\n${manifest}`,
    )
    write(join(path, 'src/lib.rs'), '')
}

function withCore(external: boolean, run: (root: string) => void): void {
    const root = mkdtempSync(join(realpathSync(tmpdir()), 'rentnerpdf graph '))
    const core = join(root, 'core')
    try {
        writeCrate(
            core,
            'rentnerpdf',
            `
[dev-dependencies]
fixture-dev = { path = "../fixture-dev" }

[features]
letterhead-redraw = []
${
    external
        ? `
typescript = ["dep:ir-codegen"]
viewer = ["dep:viewer-helper"]

[dependencies]
helper = { path = "../helper" }
ir-codegen = { path = "../ir-codegen", optional = true }
viewer-helper = { path = "../viewer-helper", optional = true }

[build-dependencies]
build-driver = { path = "../build-driver" }

[target.'cfg(target_os = "linux")'.dependencies]
platform-helper = { path = "../platform-helper" }
`
        : 'viewer = []'
}
`,
        )
        copyFileSync(
            new URL('../../../core/rust-toolchain.toml', import.meta.url),
            join(core, 'rust-toolchain.toml'),
        )
        for (const name of [
            'helper',
            'build-driver',
            'fixture-dev',
            'ir-codegen',
            'platform-helper',
            'viewer-helper',
        ]) {
            writeCrate(join(root, name), name)
        }
        execFileSync('cargo', ['generate-lockfile', '--offline'], {
            cwd: core,
            stdio: 'pipe',
        })
        run(root)
    } finally {
        rmSync(root, { recursive: true, force: true })
    }
}

test('allows test dependencies and optional npm peers', () => {
    withCore(false, (root) => {
        write(
            join(root, 'package.json'),
            JSON.stringify({
                devDependencies: { testing: '1' },
                peerDependencies: { react: '*' },
                peerDependenciesMeta: { react: { optional: true } },
            }),
        )
        expect(checkProductionDependencies(root)).toBe(nativeTargets.length + 4)
    })
}, 30_000)

test('rejects another Cargo package in the core workspace', () => {
    withCore(false, (root) => {
        write(join(root, 'package.json'), '{}')
        const core = join(root, 'core')
        writeCrate(join(core, 'helper'), 'helper')
        write(
            join(core, 'Cargo.toml'),
            '[workspace]\nmembers = ["helper"]\nresolver = "3"\n',
        )
        expect(() => checkProductionDependencies(root)).toThrow(
            'core/Cargo.toml',
        )
    })
}, 30_000)

test('rejects local, build, feature-specific, platform and npm dependencies', () => {
    withCore(true, (root) => {
        write(
            join(root, 'package.json'),
            JSON.stringify({
                dependencies: { runtime: '1' },
                optionalDependencies: { fallback: '1' },
                peerDependencies: { required: '1' },
                peerDependenciesMeta: { required: { optional: false } },
            }),
        )
        let message = ''
        try {
            checkProductionDependencies(root)
        } catch (error) {
            if (!(error instanceof Error)) throw error
            message = error.message
        }

        for (const [graph, name] of [
            ['Native x86_64-unknown-linux-gnu', 'build-driver'],
            ['Native x86_64-unknown-linux-gnu', 'platform-helper'],
            ['WASM engine', 'helper'],
            ['WASM viewer', 'viewer-helper'],
            ['Engine with all features', 'ir-codegen'],
        ]) {
            expect(message).toContain(
                `${graph} — rentnerpdf v1.1.0 (${join(root, 'core')}) -> ${name} v1.1.0`,
            )
        }
        expect(message).not.toMatch(
            /Native x86_64-pc-windows-msvc .* -> platform-helper/,
        )
        expect(message).not.toMatch(/WASM engine .* -> viewer-helper/)
        expect(message).not.toContain('fixture-dev')
        expect(message).toContain(
            'package.json declares runtime in dependencies',
        )
        expect(message).toContain(
            'package.json declares fallback in optionalDependencies',
        )
        expect(message).toContain(
            'package.json declares required peer dependency required',
        )
    })
}, 30_000)
