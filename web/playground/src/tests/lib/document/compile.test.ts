// The editor's TSX becomes a module that imports the package. Loading the
// transpiler can fail, e.g. offline or after a redeploy.
import { afterAll, expect, mock, test } from 'bun:test'
import { createRequire } from 'node:module'
import { packageExports } from '../../../lib/editor/completions.ts'

// Sucrase's ES module build: Bun resolves 'sucrase' to the CommonJS one, so
// mocking 'sucrase' leaves this one alone.
const sucrase = createRequire(import.meta.url)(
    'sucrase/dist/esm/index.js',
) as typeof import('sucrase')

/**
 * Another test file may have loaded the transpiler before. The imports in
 * the tests below then load it again.
 */
function unloadTranspiler(): void {
    const { cache } = createRequire(import.meta.url)
    for (const path of Object.keys(cache))
        if (/[\\/](?:sucrase[\\/].*|(?:compile|transpile)\.ts)$/.test(path))
            delete cache[path]
}

afterAll(async () => {
    await mock.module('sucrase', () => sucrase)
})

test('a failed load of the transpiler is a problem and is retried', async () => {
    unloadTranspiler()
    await mock.module('sucrase', () => {
        throw new TypeError('Failed to fetch dynamically imported module')
    })
    const { compileSource } = await import('../../../lib/document/compile.ts')
    const { transpileDocument } =
        await import('../../../lib/transpile/transpile.ts')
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

test('the package exports what a key after a props spread imports', async () => {
    const { transpileDocument } =
        await import('../../../lib/transpile/transpile.ts')
    const result = await transpileDocument(
        'export default <Text {...props} key="a">x</Text>',
        'document.tsx',
    )
    if (!result.ok) throw new Error('The document did not transpile')
    const imported = [
        ...result.code.matchAll(/import \{([^}]*)\} from "@rentnerkev\/pdf"/g),
    ].flatMap(([, list = '']) =>
        list.split(',').map((name) => name.trim().split(' ')[0]),
    )
    expect(imported).toEqual(['createElement'])
    expect(packageExports).toEqual(expect.arrayContaining(imported))
})
