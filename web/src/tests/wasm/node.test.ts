// The WebAssembly backend under Node.js, from the compiled package (`dist/`,
// built by `bun run build`) and the local WebAssembly build.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

const entry = new URL('../../../../dist/index.js', import.meta.url)
const loader = new URL('../../../../dist/wasm/loader.js', import.meta.url)
const glue = fileURLToPath(
    new URL('../../wasm/pkg/rentnerpdf_wasm.js', import.meta.url),
)

const script = `
import { createEngine, document, image, page, text } from ${JSON.stringify(entry.href)}
import { readFileSync } from 'node:fs'
const png = new Uint8Array(readFileSync(process.argv[1]))
const engine = await createEngine({ backend: 'wasm' })
const result = await engine.renderDetailed(
    document({}, [page({}, [text('Hello from Node.js'), image({ src: png })])]),
)
const sync = engine.renderSync(document({}, [page({}, [text('sync')])]))
console.log(JSON.stringify({
    backend: engine.backend,
    pageCount: result.pageCount,
    header: new TextDecoder().decode(result.pdf.subarray(0, 5)),
    images: new TextDecoder('latin1').decode(result.pdf).split('/Subtype/Image').length - 1,
    sync: sync.length > 0,
}))
`

describe('WebAssembly backend in Node.js', () => {
    test('overlaps the module read with glue import and preserves retry and fallback', () => {
        const temporary = mkdtempSync(join(tmpdir(), 'rentnerpdf-wasm-'))
        try {
            const override = join(temporary, 'glue.mjs')
            writeFileSync(
                override,
                `
if (globalThis.reads !== 1) throw new Error('module read did not start before import')
export default ({ module_or_path: bytes }) => { globalThis.source = [...bytes] }
`,
            )
            const child = `
import assert from 'node:assert/strict'
import { loadWasmBinding } from ${JSON.stringify(loader.href)}
const filesystem = process.getBuiltinModule('fs')
const read = filesystem.promises.readFile
globalThis.reads = 0
filesystem.promises.readFile = (file, ...args) => {
    if (String(file).endsWith('/rentnerpdf_wasm_bg.wasm')) globalThis.reads++
    return read(file, ...args)
}
await assert.rejects(loadWasmBinding(), {
    code: 'ENOENT',
}, 'an importable override with no module does not fall back')
const first = loadWasmBinding(Uint8Array.of(1, 2, 3))
assert.strictEqual(loadWasmBinding(), first, 'one in-flight initialization')
await first
assert.deepEqual(globalThis.source, [1, 2, 3])
assert.equal(globalThis.reads, 1, 'explicit bytes bypass local reads')

process.env.RENTNERPDF_WASM_PATH += '-missing'
const fallback = await import(${JSON.stringify(`${loader.href}?fallback`)})
const binding = await fallback.loadWasmBinding()
assert.equal(typeof binding.irVersion, 'function', 'failed import falls back')
assert.equal(globalThis.reads, 3, 'one read per file candidate')
`
            const run = spawnSync(
                'node',
                ['--input-type=module', '--eval', child],
                {
                    encoding: 'utf8',
                    env: { ...process.env, RENTNERPDF_WASM_PATH: override },
                    timeout: 10_000,
                },
            )
            expect(run.stderr).toBe('')
            expect(run.status).toBe(0)
        } finally {
            rmSync(temporary, { recursive: true, force: true })
        }
    })

    test('reads a module given as a file: URL from disk', () => {
        const temporary = mkdtempSync(join(tmpdir(), 'rentnerpdf-wasm-'))
        try {
            const override = join(temporary, 'glue.mjs')
            writeFileSync(
                override,
                'export default ({ module_or_path: bytes }) => { globalThis.source = [...bytes] }',
            )
            const module = join(temporary, 'engine.wasm')
            writeFileSync(module, Uint8Array.of(4, 5, 6))
            // Node's fetch cannot load file: URLs, so the glue must get bytes.
            const child = `
import assert from 'node:assert/strict'
import { pathToFileURL } from 'node:url'
const url = pathToFileURL(process.argv[1])
const { loadWasmBinding } = await import(${JSON.stringify(loader.href)})
await loadWasmBinding(url)
assert.deepEqual(globalThis.source, [4, 5, 6], 'a URL object')
globalThis.source = undefined
const fresh = await import(${JSON.stringify(`${loader.href}?string`)})
await fresh.loadWasmBinding(url.href)
assert.deepEqual(globalThis.source, [4, 5, 6], 'a URL string')
`
            const run = spawnSync(
                'node',
                ['--input-type=module', '--eval', child, module],
                {
                    encoding: 'utf8',
                    env: { ...process.env, RENTNERPDF_WASM_PATH: override },
                    timeout: 10_000,
                },
            )
            expect(run.stderr).toBe('')
            expect(run.status).toBe(0)
        } finally {
            rmSync(temporary, { recursive: true, force: true })
        }
    })

    test('renders text and images from the compiled package', () => {
        if (!existsSync(fileURLToPath(entry))) {
            throw new Error(
                'Run bun run build before the tests (dist/ is missing)',
            )
        }
        const run = spawnSync(
            'node',
            [
                '--input-type=module',
                '--eval',
                script,
                fileURLToPath(
                    new URL(
                        '../../../../fixtures/images/rgb.png',
                        import.meta.url,
                    ),
                ),
            ],
            {
                encoding: 'utf8',
                env: { ...process.env, RENTNERPDF_WASM_PATH: glue },
                timeout: 60_000,
            },
        )
        expect(run.stderr).toBe('')
        expect(JSON.parse(run.stdout)).toEqual({
            backend: 'wasm',
            pageCount: 1,
            header: '%PDF-',
            images: 1,
            sync: true,
        })
    })
})
