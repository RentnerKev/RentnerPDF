import { describe, expect, test } from 'bun:test'
import packageJson from '../../../../package.json' with { type: 'json' }
import { engineVersion } from '../../index.ts'

describe('engineVersion', () => {
    test('reports the native engine version in lockstep with the package', () => {
        expect(engineVersion()).toBe(packageJson.version)
    })
})
