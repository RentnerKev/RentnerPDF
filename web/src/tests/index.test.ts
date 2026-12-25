import { describe, expect, test } from 'bun:test'
import { existsSync } from 'node:fs'
import packageJson from '../../../package.json' with { type: 'json' }
import * as entry from '../index.ts'
import * as tailwindMerge from '../tailwind-merge.ts'
import * as worker from '../worker.ts'

/** The bindings of `alias` that `root` exports under the same names. */
function sameBindings(
    root: Record<string, unknown>,
    alias: Record<string, unknown>,
): Record<string, boolean> {
    return Object.fromEntries(
        Object.entries(alias).map(([name, value]) => [
            name,
            root[name] === value,
        ]),
    )
}

describe('root entry', () => {
    test('exports the bindings of /worker and /tailwind-merge', () => {
        expect(sameBindings(entry, worker)).toEqual({
            createWorkerEngine: true,
            serveRenderWorker: true,
        })
        expect(sameBindings(entry, tailwindMerge)).toEqual({
            isLineCount: true,
            rentnerPdfMergeConfig: true,
        })
    })

    test('exports the same bindings as the aliases in the built package', async () => {
        const packageRoot = new URL('../../../', import.meta.url)
        if (!existsSync(new URL('dist/', packageRoot)))
            throw new Error('Run bun run build:ts first')
        async function load(
            entryPath: string,
        ): Promise<Record<string, unknown>> {
            return (await import(
                new URL(entryPath, packageRoot).href
            )) as Record<string, unknown>
        }
        const [root, distWorker, distTailwindMerge] = await Promise.all([
            load(packageJson.exports['.'].import),
            load(packageJson.exports['./worker'].import),
            load(packageJson.exports['./tailwind-merge'].import),
        ])
        for (const alias of [distWorker, distTailwindMerge])
            expect(Object.values(sameBindings(root, alias))).not.toContain(
                false,
            )
        expect(Object.keys(distWorker).toSorted()).toEqual([
            'createWorkerEngine',
            'serveRenderWorker',
        ])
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
