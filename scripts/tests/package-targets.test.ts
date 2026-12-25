import { describe, expect, test } from 'bun:test'
import {
    hostTargetName,
    nativeTarget,
    validPackageIndex,
    validRootManifest,
} from '../package-targets.ts'
import { rootManifest as raw } from './support/root-manifest.ts'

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
        function platform(version: string) {
            return {
                name: platformName,
                version,
                file: `rentnerkev-pdf-win32-x64-msvc-${version}.tgz`,
                manifest: { name: platformName, version },
            }
        }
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
