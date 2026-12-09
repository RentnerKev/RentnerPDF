// Loading the transpiler can fail, e.g. offline or after a redeploy.
import { afterAll, expect, mock, test } from 'bun:test'
import { createRequire } from 'node:module'
import { compileSource } from '../src/lib/document/compile.ts'
import { transpileDocument } from '../src/lib/transpile/transpile.ts'

// Sucrase's ES module build: Bun resolves 'sucrase' to the CommonJS one, so
// mocking 'sucrase' leaves this one alone.
const sucrase = createRequire(import.meta.url)(
    'sucrase/dist/esm/index.js',
) as typeof import('sucrase')

afterAll(async () => {
    await mock.module('sucrase', () => sucrase)
})

test('a failed load of the transpiler is a problem and is retried', async () => {
    await mock.module('sucrase', () => {
        throw new TypeError('Failed to fetch dynamically imported module')
    })
    const compiled = await compileSource(
        'export default 1',
        'document.tsx',
        new AbortController().signal,
    )
    expect(compiled).toEqual({
        problems: [
            expect.objectContaining({
                kind: 'error',
                message: 'Failed to fetch dynamically imported module',
            }),
        ],
        origin: { file: 'document.tsx' },
    })

    await mock.module('sucrase', () => sucrase)
    expect(await transpileDocument('<Text />', 'document.tsx')).toEqual({
        ok: true,
        code: expect.stringContaining('jsxDEV'),
    })
})
