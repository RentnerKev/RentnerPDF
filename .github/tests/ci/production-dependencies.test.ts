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
import { nativeTargets } from '../../scripts/release/packages.ts'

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

function withWorkspace(run: (root: string) => void): void {
    const root = mkdtempSync(join(realpathSync(tmpdir()), 'rentnerpdf graph '))
    const core = join(root, 'core')
    try {
        write(
            join(core, 'Cargo.toml'),
            '[workspace]\nresolver = "3"\nmembers = ["engine", "pdf", "viewer"]\n',
        )
        copyFileSync(
            new URL('../../../core/rust-toolchain.toml', import.meta.url),
            join(core, 'rust-toolchain.toml'),
        )
        writeCrate(
            join(core, 'engine'),
            'rentnerpdf',
            `
[features]
letterhead-redraw = []
typescript = ["dep:ir-codegen"]

[dependencies]
rentnerpdf-pdf = { path = "../pdf" }
ir-codegen = { path = "../../external/ir-codegen", optional = true }

[dev-dependencies]
fixture-dev = { path = "../../external/fixture-dev" }
`,
        )
        writeCrate(
            join(core, 'pdf'),
            'rentnerpdf-pdf',
            `
[build-dependencies]
build-driver = { path = "../../external/build-driver" }

[target.'cfg(target_os = "linux")'.dependencies]
platform-helper = { path = "../../external/platform-helper" }
`,
        )
        writeCrate(
            join(core, 'viewer'),
            'rentnerpdf-viewer',
            `
[target.'cfg(target_arch = "wasm32")'.dependencies]
viewer-helper = { path = "../../external/viewer-helper" }
`,
        )
        for (const name of [
            'build-driver',
            'fixture-dev',
            'ir-codegen',
            'platform-helper',
            'viewer-helper',
        ]) {
            writeCrate(join(root, 'external', name), name)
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

function pathAllowance(root: string, name: string): string {
    return `${name}@1 (${join(root, 'external', name)})`
}

test('checks every product graph and accepts reviewed sources and optional npm peers', () => {
    withWorkspace((root) => {
        write(
            join(root, 'package.json'),
            JSON.stringify({
                devDependencies: { tool: '1' },
                peerDependencies: { consumer: '1' },
                peerDependenciesMeta: { consumer: { optional: true } },
            }),
        )
        expect(
            checkProductionDependencies(root, {
                [pathAllowance(root, 'build-driver')]:
                    '#1 Native build fixture',
                [pathAllowance(root, 'ir-codegen')]: {
                    allFeaturesOnly: '#2 Optional type generation fixture',
                },
                [pathAllowance(root, 'platform-helper')]: '#3 Linux fixture',
                [pathAllowance(root, 'viewer-helper')]:
                    '#4 WASM viewer fixture',
            }),
        ).toBe(nativeTargets.length + 3)
    })
}, 30_000)

test('reports package paths, new npm dependencies and unused allowances', () => {
    withWorkspace((root) => {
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
            checkProductionDependencies(root, {
                'build-driver@1': '#1 Different source',
                [pathAllowance(root, 'build-driver')]: {
                    allFeaturesOnly:
                        '#2 Exception limited to the all-features graph',
                },
            })
        } catch (error) {
            if (!(error instanceof Error)) throw error
            message = error.message
        }

        expect(message).toContain(
            'Native x86_64-unknown-linux-gnu — rentnerpdf v1.1.0 -> rentnerpdf-pdf v1.1.0 -> build-driver v1.1.0',
        )
        expect(message).toContain(
            'Engine with all features — rentnerpdf v1.1.0 -> ir-codegen v1.1.0',
        )
        expect(message).toContain(
            'WASM viewer — rentnerpdf-viewer v1.1.0 -> viewer-helper v1.1.0',
        )
        expect(message).toContain(
            'Native x86_64-unknown-linux-gnu — rentnerpdf v1.1.0 -> rentnerpdf-pdf v1.1.0 -> platform-helper v1.1.0',
        )
        expect(message).not.toContain(
            'Native x86_64-pc-windows-msvc — rentnerpdf v1.1.0 -> rentnerpdf-pdf v1.1.0 -> platform-helper v1.1.0',
        )
        expect(message).not.toContain(
            'Engine with all features — rentnerpdf v1.1.0 -> rentnerpdf-pdf v1.1.0 -> build-driver',
        )
        expect(message).not.toContain('fixture-dev')
        expect(message).toContain(
            'Remove unused Cargo allowance build-driver@1',
        )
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
