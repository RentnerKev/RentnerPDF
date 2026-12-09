import { describe, expect, test } from 'bun:test'
import { mkdir, mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { localBuild, nativeBinaryName } from '../../lib/local-build.ts'

describe('nativeBinaryName', () => {
    test('names the binary the native loader picks', () => {
        expect(nativeBinaryName('win32', 'x64', () => false)).toBe(
            'rentnerpdf.win32-x64-msvc.node',
        )
        expect(nativeBinaryName('linux', 'arm64', () => false)).toBe(
            'rentnerpdf.linux-arm64-gnu.node',
        )
        expect(nativeBinaryName('linux', 'x64', () => true)).toBe(
            'rentnerpdf.linux-x64-musl.node',
        )
        expect(nativeBinaryName('darwin', 'arm64', () => false)).toBeUndefined()
        expect(nativeBinaryName('win32', 'ia32', () => false)).toBeUndefined()
    })
})

const host = nativeBinaryName()

describe.skipIf(host === undefined)('localBuild', () => {
    // A cross-build for another platform sorts before this one on Windows.
    const foreign =
        host === 'rentnerpdf.linux-x64-gnu.node'
            ? 'rentnerpdf.linux-x64-musl.node'
            : 'rentnerpdf.linux-x64-gnu.node'

    const withCheckout = async (
        binaries: readonly string[],
        use: (root: string) => void,
    ): Promise<void> => {
        const root = await mkdtemp(join(tmpdir(), 'rentnerpdf-local-build-'))
        try {
            const native = join(root, 'web', 'src', 'native')
            await Promise.all([
                mkdir(join(root, 'dist'), { recursive: true }),
                mkdir(native, { recursive: true }),
            ])
            await Promise.all([
                writeFile(join(root, 'dist', 'index.js'), ''),
                writeFile(join(root, 'dist', 'jsx-runtime.js'), ''),
                ...binaries.map((name) => writeFile(join(native, name), '')),
            ])
            use(root)
        } finally {
            await rm(root, { recursive: true, force: true })
        }
    }

    test('uses the binary for this platform next to other targets', () =>
        withCheckout([foreign, host ?? ''], (root) => {
            expect(localBuild(root)?.native).toBe(
                join(root, 'web', 'src', 'native', host ?? ''),
            )
        }))

    test('is missing when only another platform is built', () =>
        withCheckout([foreign], (root) => {
            expect(localBuild(root)).toBeUndefined()
        }))
})
