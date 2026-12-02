import { describe, expect, test } from 'bun:test'
import {
    hostTargetName,
    nativeTarget,
    releasePackageManifest,
    validPackageIndex,
    validRootManifest,
} from '../../scripts/release/packages.ts'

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
        targets: [
            'x86_64-pc-windows-msvc',
            'aarch64-pc-windows-msvc',
            'x86_64-unknown-linux-gnu',
            'x86_64-unknown-linux-musl',
            'aarch64-unknown-linux-gnu',
            'aarch64-unknown-linux-musl',
        ],
    },
}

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

describe('native targets', () => {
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

describe('published package', () => {
    test('uses the single product identity and strips development fields', () => {
        const manifest = releasePackageManifest(raw)
        for (const field of [
            'private',
            'scripts',
            'devDependencies',
            'napi',
            'packageManager',
            'os',
            'cpu',
            'libc',
            'optionalDependencies',
            'peerDependencies',
        ])
            expect(manifest).not.toHaveProperty(field)
        expect(manifest.name).toBe('@rentnerkev/pdf')
        expect(manifest.exports).toEqual(raw.exports)
    })

    test('preserves the optional React peers', () => {
        const manifest = releasePackageManifest({
            ...raw,
            peerDependencies: { react: '^19.0.0', 'react-dom': '^19.0.0' },
            peerDependenciesMeta: {
                react: { optional: true },
                'react-dom': { optional: true },
            },
        })
        expect(manifest.peerDependencies).toEqual({
            react: '^19.0.0',
            'react-dom': '^19.0.0',
        })
        expect(manifest.peerDependenciesMeta).toEqual({
            react: { optional: true },
            'react-dom': { optional: true },
        })
    })
    test('rejects dependencies on the former engine packages', () => {
        expect(() =>
            releasePackageManifest({
                ...raw,
                optionalDependencies: {
                    '@rentnerkev/pdf-linux-x64-gnu': '1.2.3',
                },
            }),
        ).toThrow('All RentnerPDF engines must ship in @rentnerkev/pdf')
    })
    test('requires the complete build matrix and a private source manifest', () => {
        expect(() =>
            releasePackageManifest({ ...raw, private: false }),
        ).toThrow()
        expect(() =>
            releasePackageManifest({
                ...raw,
                napi: { ...raw.napi, targets: raw.napi.targets.slice(1) },
            }),
        ).toThrow()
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
        expect(validPackageIndex([entry, entry])).toBe(false)
    })
})
