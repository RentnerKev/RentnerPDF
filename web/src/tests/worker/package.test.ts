// The render worker from the package root: bundled for browsers it needs
// neither React nor the native addon.
import { expect, test } from 'bun:test'
import { fileURLToPath } from 'node:url'

const root = fileURLToPath(new URL('../../index.ts', import.meta.url))

test('the worker functions bundle without React or the native addon', async () => {
    const result = await Bun.build({
        entrypoints: ['worker-functions.ts'],
        target: 'browser',
        format: 'esm',
        throw: false,
        plugins: [
            {
                name: 'worker functions',
                setup(builder) {
                    builder.onResolve(
                        { filter: /^worker-functions\.ts$/ },
                        ({ path }) => ({ path, namespace: 'fixture' }),
                    )
                    builder.onLoad(
                        { filter: /.*/, namespace: 'fixture' },
                        () => ({
                            contents: `export { createWorkerEngine, serveRenderWorker } from ${JSON.stringify(root)}`,
                            loader: 'ts',
                        }),
                    )
                },
            },
        ],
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
