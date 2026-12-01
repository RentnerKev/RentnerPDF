import { describe, expect, test } from 'bun:test'
import {
    hostTargetName,
    mainManifest,
    nativeTarget,
    platformManifest,
    validPackageIndex,
    validRootManifest,
    wasmManifest,
} from '../../scripts/release/packages.ts'
import type { RootManifest } from '../../scripts/release/Types/packages.types.ts'

const raw = {
    name: '@rentnerkev/pdf',
    version: '1.2.3',
    private: true,
    description: 'PDF engine',
    license: 'MIT',
    type: 'module',
    exports: { '.': { types: './dist/index.d.ts', import: './dist/index.js' } },
    files: ['dist', 'README.md', 'LICENSE'],
    engines: { node: '>=22.14.0', bun: '>=1.4.0' },
    scripts: { build: 'bun run build:native' },
    devDependencies: { typescript: '7.0.2' },
    packageManager: 'bun@1.4.5',
    repository: {
        type: 'git',
        url: 'git+https://github.com/RentnerKev/RentnerPDF.git',
    },
    homepage: 'https://github.com/RentnerKev/RentnerPDF',
    bugs: { url: 'https://github.com/RentnerKev/RentnerPDF/issues' },
    publishConfig: { access: 'public', registry: 'https://registry.npmjs.org' },
    napi: {
        binaryName: 'rentnerpdf',
        packageName: '@rentnerkev/pdf',
        targets: ['x86_64-unknown-linux-musl', 'aarch64-pc-windows-msvc'],
    },
}
const root = raw as unknown as RootManifest

describe('root manifest validation', () => {
    test('accepts the RentnerPDF manifest', () => {
        expect(validRootManifest(raw)).toBe(true)
    })

    test('rejects foreign identities, invalid versions and unknown targets', () => {
        for (const changed of [
            { ...raw, name: '@rentnerkev/table' },
            { ...raw, version: '1.2' },
            { ...raw, license: 'Apache-2.0' },
            {
                ...raw,
                napi: { ...raw.napi, targets: ['riscv64gc-unknown-linux-gnu'] },
            },
            { ...raw, napi: { ...raw.napi, targets: [] } },
        ])
            expect(validRootManifest(changed)).toBe(false)
    })
})

describe('platform packages', () => {
    test('restrict installation by os, cpu and libc', () => {
        const manifest = platformManifest(
            root,
            nativeTarget('x86_64-unknown-linux-musl'),
        )
        expect(manifest).toMatchObject({
            name: '@rentnerkev/pdf-linux-x64-musl',
            version: '1.2.3',
            license: 'MIT',
            os: ['linux'],
            cpu: ['x64'],
            libc: ['musl'],
            main: 'rentnerpdf.linux-x64-musl.node',
            files: [
                'rentnerpdf.linux-x64-musl.node',
                'LICENSE',
                'THIRD_PARTY_NOTICES.md',
            ],
            engines: { node: '>=22.14.0' },
        })
        expect(
            platformManifest(root, nativeTarget('aarch64-pc-windows-msvc')),
        ).not.toHaveProperty('libc')
    })

    test('maps hosts to napi-rs target names', () => {
        expect(hostTargetName('win32', 'arm64')).toBe('win32-arm64-msvc')
        expect(hostTargetName('linux', 'x64')).toBe('linux-x64-gnu')
        expect(hostTargetName('linux', 'arm64', true)).toBe('linux-arm64-musl')
        expect(() => hostTargetName('freebsd', 'x64')).toThrow(
            'Unsupported host',
        )
        expect(() => nativeTarget('i686-pc-windows-msvc')).toThrow()
    })
})

describe('main package', () => {
    test('drops development fields and pins staged platform packages', () => {
        const manifest = mainManifest(raw, root, [
            nativeTarget('x86_64-unknown-linux-musl'),
            nativeTarget('aarch64-pc-windows-msvc'),
        ])
        for (const field of [
            'private',
            'scripts',
            'devDependencies',
            'napi',
            'packageManager',
        ])
            expect(manifest).not.toHaveProperty(field)
        expect(manifest.optionalDependencies).toEqual({
            '@rentnerkev/pdf-linux-x64-musl': '1.2.3',
            '@rentnerkev/pdf-win32-arm64-msvc': '1.2.3',
        })
        expect(manifest.exports).toEqual(raw.exports)
    })

    test('declares the WebAssembly package as an optional exact peer', () => {
        const manifest = mainManifest(raw, root, [
            nativeTarget('x86_64-unknown-linux-gnu'),
        ])
        expect(manifest.peerDependencies).toEqual({
            '@rentnerkev/pdf-wasm': '1.2.3',
        })
        expect(manifest.peerDependenciesMeta).toEqual({
            '@rentnerkev/pdf-wasm': { optional: true },
        })
    })

    test('keeps the optional React peers next to the WebAssembly peer', () => {
        const manifest = mainManifest(
            {
                ...raw,
                peerDependencies: { react: '^19.0.0', 'react-dom': '^19.0.0' },
                peerDependenciesMeta: {
                    react: { optional: true },
                    'react-dom': { optional: true },
                },
            },
            root,
            [nativeTarget('x86_64-unknown-linux-gnu')],
        )
        expect(manifest.peerDependencies).toEqual({
            react: '^19.0.0',
            'react-dom': '^19.0.0',
            '@rentnerkev/pdf-wasm': '1.2.3',
        })
        expect(manifest.peerDependenciesMeta).toEqual({
            react: { optional: true },
            'react-dom': { optional: true },
            '@rentnerkev/pdf-wasm': { optional: true },
        })
    })
})

describe('wasm package', () => {
    test('exports the module and the wasm binary', () => {
        const manifest = wasmManifest(root)
        expect(manifest).toMatchObject({
            name: '@rentnerkev/pdf-wasm',
            version: '1.2.3',
            type: 'module',
            sideEffects: false,
        })
        expect(manifest.exports).toHaveProperty(['./rentnerpdf_wasm_bg.wasm'])
        expect(manifest.files).toContain('rentnerpdf_wasm_bg.wasm')
        expect(manifest.files).toContain('THIRD_PARTY_NOTICES.md')
    })
})

describe('package index', () => {
    test('accepts staged entries and rejects foreign names or unsafe files', () => {
        const entry = {
            name: '@rentnerkev/pdf',
            version: '1.2.3',
            file: 'rentnerkev-pdf-1.2.3.tgz',
            manifest: { name: '@rentnerkev/pdf', version: '1.2.3' },
        }
        expect(validPackageIndex([entry])).toBe(true)
        for (const changed of [
            { ...entry, name: 'left-pad' },
            { ...entry, file: '../evil.tgz' },
            {
                ...entry,
                manifest: { name: '@rentnerkev/pdf', version: '9.9.9' },
            },
        ])
            expect(validPackageIndex([changed])).toBe(false)
        expect(validPackageIndex([])).toBe(false)
    })
})
