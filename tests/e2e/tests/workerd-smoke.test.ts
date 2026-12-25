import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { join, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    checkWorkerUpload,
    parseWorkerdOptions,
} from '../scripts/workerd-smoke.ts'

const fixture = fileURLToPath(
    new URL('../fixtures/cloudflare-workers/', import.meta.url),
)

const hash = 'a'.repeat(40)
function upload(...names: string[]) {
    return names.map((name) => ({ path: join('dist', name), size: 100 }))
}
function bytes() {
    return new Uint8Array(100)
}

test('parses the package index', () => {
    expect(parseWorkerdOptions([])).toEqual({
        index: resolve('packages/index.json'),
    })
    expect(parseWorkerdOptions(['--index', 'out/index.json'])).toEqual({
        index: resolve('out/index.json'),
    })
})

test('measures the upload without source maps and README', () => {
    const files = upload(
        'index.js',
        'index.js.map',
        'README.md',
        `${hash}-rentnerpdf_wasm_bg.wasm`,
        `${hash}-rentnerpdf_invoice.wasm`,
        `${hash}-NotoSans-Regular.ttf`,
        `${hash}-NotoSans-Bold.ttf`,
    )
    const result = checkWorkerUpload(files, bytes)
    expect(result.modules).toEqual([
        'NotoSans-Bold.ttf',
        'NotoSans-Regular.ttf',
        'rentnerpdf_invoice.wasm',
        'rentnerpdf_wasm_bg.wasm',
    ])
    expect(result.bytes).toBe(500)
    expect(result.gzipBytes).toBeGreaterThan(0)
})

test('requires the bundled WebAssembly modules and only the imported fonts', () => {
    expect(() =>
        checkWorkerUpload(
            upload(
                'index.js',
                `${hash}-rentnerpdf_invoice.wasm`,
                `${hash}-NotoSans-Regular.ttf`,
                `${hash}-NotoSans-Bold.ttf`,
            ),
            bytes,
        ),
    ).toThrow('rentnerpdf_wasm_bg.wasm')
    expect(() =>
        checkWorkerUpload(
            upload(
                'index.js',
                `${hash}-rentnerpdf_wasm_bg.wasm`,
                `${hash}-NotoSans-Regular.ttf`,
                `${hash}-NotoSans-Bold.ttf`,
            ),
            bytes,
        ),
    ).toThrow('rentnerpdf_invoice.wasm')
    expect(() =>
        checkWorkerUpload(
            upload(
                'index.js',
                `${hash}-rentnerpdf_wasm_bg.wasm`,
                `${hash}-rentnerpdf_invoice.wasm`,
                `${hash}-NotoSans-Regular.ttf`,
                `${hash}-NotoSans-Bold.ttf`,
                `${hash}-NotoSans-Italic.ttf`,
            ),
            bytes,
        ),
    ).toThrow('NotoSans-Italic.ttf')
})

test('the fixture imports the fonts the check expects', () => {
    const source = readFileSync(join(fixture, 'src/index.tsx'), 'utf8')
    const fonts = [
        ...source.matchAll(/from '@rentnerkev\/pdf\/fonts\/([\w-]+\.ttf)'/g),
    ].map(([, font]) => font)
    // eslint-disable-next-line @typescript-eslint/require-array-sort-compare -- code unit order of file names
    expect(fonts.toSorted()).toEqual([
        'NotoSans-Bold.ttf',
        'NotoSans-Regular.ttf',
    ])
    expect(source).toContain('defaultFont: false')
})

test('enforces the 64 MiB uncompressed bundle limit', () => {
    const limit = 64 * 1024 * 1024
    const entry = { path: join('dist', 'index.js'), size: limit - 400 }
    const modules = upload(
        `${hash}-rentnerpdf_wasm_bg.wasm`,
        `${hash}-rentnerpdf_invoice.wasm`,
        `${hash}-NotoSans-Regular.ttf`,
        `${hash}-NotoSans-Bold.ttf`,
    )
    expect(checkWorkerUpload([entry, ...modules], bytes).bytes).toBe(limit)
    expect(() =>
        checkWorkerUpload(
            [{ ...entry, size: entry.size + 1 }, ...modules],
            bytes,
        ),
    ).toThrow('above the 64 MiB limit')
})
