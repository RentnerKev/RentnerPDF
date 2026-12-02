import { describe, expect, test } from 'bun:test'
import packageJson from '../../../package.json' with { type: 'json' }
import * as entry from '../index.ts'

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
