import { describe, expect, test } from 'bun:test'
import { join } from 'node:path'
import { tmpdir } from 'node:os'
import { linuxUsesMusl } from '../../native/linux-libc.ts'
import { loadNativeBinding, nativeTargetName } from '../../native/loader.ts'

describe('nativeTargetName', () => {
    test('maps every supported platform to its package name suffix', () => {
        expect(nativeTargetName('win32', 'x64', false)).toBe('win32-x64-msvc')
        expect(nativeTargetName('win32', 'arm64', false)).toBe(
            'win32-arm64-msvc',
        )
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

const withoutLdd = (path: string) => {
    if (path === '/proc/self/maps') return 'unrecognized mapping'
    throw new Error('Missing ldd')
}

describe('linuxUsesMusl', () => {
    test('prefers the loaded libc over the libc a filesystem helper uses', () => {
        for (const [module, ldd, expected] of [
            ['libc.so.6', 'musl libc', false],
            ['ld-musl-aarch64.so.1', 'GNU C Library', true],
        ] as const) {
            const reads: string[] = []
            expect(
                linuxUsesMusl(
                    (path) => {
                        reads.push(path)
                        return path === '/proc/self/maps'
                            ? `abcd-efab r-xp 000000 00:01 1234 /lib/${module} (deleted)\n`
                            : ldd
                    },
                    () => {
                        throw new Error(
                            'Unambiguous mapped libc does not need a process report',
                        )
                    },
                ),
            ).toBe(expected)
            expect(reads).toEqual(['/proc/self/maps'])
        }
    })

    test('uses the runtime report when inexpensive clues are ambiguous', () => {
        expect(
            linuxUsesMusl(withoutLdd, () => ({
                header: { glibcVersionRuntime: '2.40' },
            })),
        ).toBe(false)
        expect(linuxUsesMusl(withoutLdd, () => undefined)).toBe(true)
    })
})

describe('loadNativeBinding', () => {
    test('falls back from a missing library path to the local build', () => {
        const binding = loadNativeBinding({
            libraryPath: join(tmpdir(), 'rentnerpdf-missing.node'),
        })
        expect(typeof binding.engineVersion()).toBe('string')
    })

    test('reports the name of the missing native binary', () => {
        expect(() =>
            loadNativeBinding({ libraryPath: '', target: 'linux-arm64-musl' }),
        ).toThrow('rentnerpdf.linux-arm64-musl.node')
    })

    test('reports unsupported platforms', () => {
        expect(() =>
            loadNativeBinding({ libraryPath: '', target: '' }),
        ).toThrow('no native binding')
    })

    test('rejects unknown targets before trying package or file paths', () => {
        expect(() =>
            loadNativeBinding({
                libraryPath: '',
                target: '../linux-x64-gnu',
            }),
        ).toThrow('no native binding')
    })
})
