// The WebAssembly backend under Node.js, from the compiled package (`dist/`,
// built by `bun run build`) and the local WebAssembly build.
import { describe, expect, test } from 'bun:test'
import { spawnSync } from 'node:child_process'
import { existsSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

const entry = new URL('../../../../dist/index.js', import.meta.url)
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
