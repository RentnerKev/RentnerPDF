import { describe, expect, test } from 'bun:test'
import { selectNativeInputs } from '../../scripts/release/assemble-packages.ts'
import {
    hostTargetName,
    nativeTarget,
    nativePackageManifest,
    releasePackageManifest,
    validPackageIndex,
    validRootManifest,
} from '../../scripts/release/packages.ts'

const raw = {
    name: '@rentnerkev/pdf',
    version: '1.2.3',
    private: true,
    workspaces: ['web/playground'],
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
    native: {
        binaryName: 'rentnerpdf',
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
                native: {
                    ...raw.native,
                    targets: ['riscv64gc-unknown-linux-gnu'],
                },
            },
            { ...raw, native: { ...raw.native, targets: [] } },
        ])
            expect(validRootManifest(changed)).toBe(false)
    })
})

describe('native targets', () => {
    test('requires exactly six distinct native inputs for a release and accepts a partial local build', () => {
        const files = raw.native.targets.map(
            (triple) => `rentnerpdf.${nativeTarget(triple).name}.node`,
        )
        expect(selectNativeInputs(raw, files, true)).toHaveLength(6)
        expect(selectNativeInputs(raw, files.slice(0, 1), false)).toHaveLength(
            1,
        )
        expect(() => selectNativeInputs(raw, files.slice(1), true)).toThrow(
            'Missing native',
        )
        expect(() =>
            selectNativeInputs(raw, [...files, files[0]!], true),
        ).toThrow('Duplicate')
        expect(() =>
            selectNativeInputs(raw, [...files, 'unexpected.node'], true),
        ).toThrow('Unexpected')
    })
    test('maps hosts to native package platform names', () => {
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
            'native',
            'packageManager',
            'workspaces',
            'os',
            'cpu',
            'libc',
            'peerDependencies',
        ])
            expect(manifest).not.toHaveProperty(field)
        expect(manifest.name).toBe('@rentnerkev/pdf')
        expect(manifest.exports).toEqual(raw.exports)
        expect(manifest.optionalDependencies).toEqual(
            Object.fromEntries(
                raw.native.targets.map((triple) => [
                    `@rentnerkev/pdf-${nativeTarget(triple).name}`,
                    raw.version,
                ]),
            ),
        )
        expect(raw).not.toHaveProperty('optionalDependencies')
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
        ).toThrow('Platform dependencies are generated')
    })
    test('requires the complete build matrix and a private source manifest', () => {
        expect(() =>
            releasePackageManifest({ ...raw, private: false }),
        ).toThrow()
        expect(() =>
            releasePackageManifest({
                ...raw,
                native: { ...raw.native, targets: raw.native.targets.slice(1) },
            }),
        ).toThrow()
    })
})

test('platform manifests expose only the matching binding and npm platform selectors', () => {
    for (const triple of raw.native.targets) {
        const target = nativeTarget(triple)
        const platform = nativePackageManifest(raw, target)
        expect(platform.main).toBe(`rentnerpdf.${target.name}.node`)
        expect(platform.files).toEqual([
            platform.main,
            'LICENSE',
            'THIRD_PARTY_NOTICES.md',
        ])
        expect(platform.os).toEqual([target.os])
        expect(platform.cpu).toEqual([target.cpu])
        expect(platform.libc).toEqual(target.libc ? [target.libc] : undefined)
        expect(platform.version).toBe(raw.version)
        expect(platform.repository).toEqual(raw.repository)
        for (const key of [
            'scripts',
            'dependencies',
            'optionalDependencies',
            'peerDependencies',
            'devDependencies',
        ])
            expect(platform).not.toHaveProperty(key)
    }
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
        const platformName = '@rentnerkev/pdf-win32-x64-msvc'
        const platform = (version: string) => ({
            name: platformName,
            version,
            file: `rentnerkev-pdf-win32-x64-msvc-${version}.tgz`,
            manifest: { name: platformName, version },
        })
        expect(validPackageIndex([platform(entry.version), entry])).toBe(true)
        expect(validPackageIndex([platform(entry.version)])).toBe(false)
        expect(validPackageIndex([entry, platform('1.2.4')])).toBe(false)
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
