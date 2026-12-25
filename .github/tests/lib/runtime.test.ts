import { expect, test } from 'bun:test'
import { parseJson } from '../../scripts/lib/runtime.ts'
import { isPackageIdentity } from '../../scripts/release/release-validation.ts'

test('validates JSON before exposing a typed automation contract', () => {
    const identity = { name: '@rentnerkev/pdf', version: '2.4.5' }
    expect(parseJson(JSON.stringify(identity), isPackageIdentity)).toEqual(
        identity,
    )
    for (const value of [null, [], {}, { name: 3, version: '2.4.5' }])
        expect(() =>
            parseJson(JSON.stringify(value), isPackageIdentity),
        ).toThrow('data shape')
    expect(() => parseJson('{', isPackageIdentity)).toThrow()
})
