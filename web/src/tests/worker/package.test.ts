// `@rentnerkev/pdf/worker` is a browser entry: exported with its types,
// and bundled for browsers it needs neither React nor the native addon.
import { describe, expect, test } from 'bun:test'
import { fileURLToPath } from 'node:url'
import packageJson from '../../../../package.json' with { type: 'json' }

describe('worker entry', () => {
    test('is exported with its types', () => {
        expect(packageJson.exports['./worker']).toEqual({
            types: './dist/worker.d.ts',
            import: './dist/worker.js',
        })
    })

    test('bundles for browsers without React or the native addon', async () => {
        const result = await Bun.build({
            entrypoints: [
                fileURLToPath(new URL('../../worker.ts', import.meta.url)),
            ],
            target: 'browser',
            format: 'esm',
            throw: false,
        })
        expect(result.success).toBe(true)
        const code = (
            await Promise.all(result.outputs.map((output) => output.text()))
        ).join('\n')
        expect(code).toContain('rentnerpdf-worker/1')
        expect(code).not.toContain('rentnerpdf.linux-x64-gnu.node')
        // React's own internals, present in any bundle that includes React.
        expect(code).not.toContain('__CLIENT_INTERNALS_DO_NOT_USE')
    })
})
