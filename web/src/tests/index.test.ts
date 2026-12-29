import { describe, expect, test } from 'bun:test'
import { existsSync } from 'node:fs'
import packageJson from '../../../package.json' with { type: 'json' }
import * as entry from '../index.ts'

describe('root entry', () => {
    test('holds the worker and the tailwind-merge config, without subpaths', async () => {
        const packageRoot = new URL('../../../', import.meta.url)
        if (!existsSync(new URL('dist/', packageRoot)))
            throw new Error('Run bun run build:ts first')
        const built = (await import(
            new URL(packageJson.exports['.'].import, packageRoot).href
        )) as typeof entry
        for (const root of [entry, built])
            expect(root).toMatchObject({
                createWorkerEngine: expect.any(Function),
                serveRenderWorker: expect.any(Function),
                isLineCount: expect.any(Function),
                rentnerPdfMergeConfig: { extend: expect.any(Object) },
            })
        for (const removed of ['./worker', './tailwind-merge'])
            expect(Object.keys(packageJson.exports)).not.toContain(removed)
    })
})

describe('Engine.version', () => {
    test('reports the engine version in lockstep with the package on both backends', async () => {
        const engines = await Promise.all(
            (['native', 'wasm'] as const).map((backend) =>
                entry.createEngine({ backend, defaultFont: false }),
            ),
        )
        try {
            expect(engines.map((engine) => engine.version)).toEqual([
                packageJson.version,
                packageJson.version,
            ])
        } finally {
            await Promise.all(engines.map((engine) => engine.close()))
        }
    })

    test('replaces the native-only engineVersion() export', () => {
        expect('engineVersion' in entry).toBe(false)
    })
})
