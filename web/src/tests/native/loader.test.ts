import { describe, expect, test } from 'bun:test'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { loadNativeBinding, nativeTargetName } from '../../native/loader.ts'

describe('nativeTargetName', () => {
    test('maps every supported platform to its napi-rs target', () => {
        expect(nativeTargetName('win32', 'x64', false)).toBe('win32-x64-msvc')
        expect(nativeTargetName('win32', 'arm64', false)).toBe(
            'win32-arm64-msvc',
        )
        expect(nativeTargetName('darwin', 'x64', false)).toBe('darwin-x64')
        expect(nativeTargetName('darwin', 'arm64', false)).toBe('darwin-arm64')
        expect(nativeTargetName('linux', 'x64', false)).toBe('linux-x64-gnu')
        expect(nativeTargetName('linux', 'x64', true)).toBe('linux-x64-musl')
        expect(nativeTargetName('linux', 'arm64', false)).toBe(
            'linux-arm64-gnu',
        )
        expect(nativeTargetName('linux', 'arm64', true)).toBe(
            'linux-arm64-musl',
        )
    })

    test('rejects platforms without a native binary', () => {
        for (const [platform, arch] of [
            ['win32', 'ia32'],
            ['linux', 'riscv64'],
            ['freebsd', 'x64'],
            ['android', 'arm64'],
        ] as const)
            expect(nativeTargetName(platform, arch, false)).toBeUndefined()
    })
})

describe('loadNativeBinding', () => {
    test('falls back from a missing library path to the local build', () => {
        const binding = loadNativeBinding({
            libraryPath: join(tmpdir(), 'rentnerpdf-missing.node'),
        })
        expect(typeof binding.engineVersion()).toBe('string')
    })

    test('reports a missing platform package with an actionable message', () => {
        expect(() =>
            loadNativeBinding({ libraryPath: '', target: 'linux-arm64-musl' }),
        ).toThrow('@rentnerkev/pdf-linux-arm64-musl')
    })

    test('reports unsupported platforms', () => {
        expect(() =>
            loadNativeBinding({ libraryPath: '', target: '' }),
        ).toThrow('no native binding')
    })
})
