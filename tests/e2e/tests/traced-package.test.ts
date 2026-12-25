import { expect, test } from 'bun:test'
import {
    mkdirSync,
    mkdtempSync,
    rmSync,
    symlinkSync,
    writeFileSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    checkTracedPackage,
    megabytes,
    outputFiles,
} from '../scripts/traced-package.ts'

const host = 'linux-x64-gnu'
const nativePackage = `@rentnerkev/pdf-${host}`
const nativeBinding = `${nativePackage}/rentnerpdf.${host}.node`
const wasm = '@rentnerkev/pdf/dist/wasm/pkg/rentnerpdf_wasm_bg.wasm'
const files = [
    '@rentnerkev/pdf/package.json',
    '@rentnerkev/pdf/dist/fonts/NotoSans-Regular.ttf',
    '@rentnerkev/pdf/dist/wasm/pkg/rentnerpdf_wasm.js',
    wasm,
    `${nativePackage}/package.json`,
    nativeBinding,
]

function traced(paths: readonly string[], modules = '/out/node_modules') {
    return paths.map((path) => ({ path: `${modules}/${path}`, size: 10 }))
}

test('does not count files again through a package directory junction', () => {
    const output = mkdtempSync(join(tmpdir(), 'rentnerpdf-traced-'))
    try {
        const real = join(output, 'actual-package')
        mkdirSync(real)
        const path = join(real, 'package.json')
        writeFileSync(path, '{}')
        symlinkSync(real, join(output, 'alias'), 'junction')
        expect(outputFiles(output)).toEqual([{ path, size: 2 }])
    } finally {
        rmSync(output, { recursive: true, force: true })
    }
})

test('accepts hoisted, isolated and Windows layouts', () => {
    expect(checkTracedPackage(traced([...files, 'react/index.js']), host)).toBe(
        60,
    )
    expect(
        checkTracedPackage(
            [
                ...traced(
                    files.slice(0, 4),
                    '/out/node_modules/.bun/@rentnerkev+pdf@1.2.0/node_modules',
                ),
                ...traced(
                    files.slice(4),
                    '/out/node_modules/.bun/@rentnerkev+pdf-linux-x64-gnu@1.2.0/node_modules',
                ),
            ],
            host,
        ),
    ).toBe(60)
    expect(
        checkTracedPackage(
            traced(files, 'C:/out/node_modules').map(({ path, size }) => ({
                path: path.replaceAll('/', '\\'),
                size,
            })),
            host,
        ),
    ).toBe(60)
})

test('requires WebAssembly and the host addon and manifest', () => {
    for (const required of [
        wasm,
        nativeBinding,
        `${nativePackage}/package.json`,
    ])
        expect(() =>
            checkTracedPackage(
                traced(files.filter((path) => path !== required)),
                host,
            ),
        ).toThrow(`lacks ${required}`)
})

test('rejects a second platform package or duplicate copies of the host package', () => {
    expect(() =>
        checkTracedPackage(
            traced([...files, '@rentnerkev/pdf-linux-arm64-gnu/package.json']),
            host,
        ),
    ).toThrow(`Expected only the ${nativePackage} native package`)
    expect(() =>
        checkTracedPackage(
            [
                ...traced(files),
                ...traced(
                    [`${nativePackage}/package.json`],
                    '/out/nested/node_modules',
                ),
            ],
            host,
        ),
    ).toThrow(`Expected only the ${nativePackage} native package`)
})

test('rejects leftover addons nested in the main package', () => {
    expect(() =>
        checkTracedPackage(
            traced([
                ...files,
                `@rentnerkev/pdf/dist/native/rentnerpdf.${host}.node`,
            ]),
            host,
        ),
    ).toThrow(`Expected only ${nativeBinding}`)
})

test('formats sizes in megabytes', () => {
    expect(megabytes(17.25 * 1024 * 1024)).toBe('17.3 MB')
})
