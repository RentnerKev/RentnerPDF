import { expect, test } from 'bun:test'
import { signatureAssetExists } from '../../scripts/release/signature.ts'

const digest = `sha256:${'a'.repeat(64)}`
const signature = {
    name: 'npm-provenance.intoto.jsonl',
    state: 'uploaded',
    digest,
}

test('only an uploaded signature with the same digest satisfies a retry', () => {
    expect(signatureAssetExists([], digest)).toBe(false)
    expect(
        signatureAssetExists([{ ...signature, name: 'other.jsonl' }], digest),
    ).toBe(false)
    expect(signatureAssetExists([signature], digest)).toBe(true)
    for (const assets of [
        [{ ...signature, digest: `sha256:${'b'.repeat(64)}` }],
        [{ ...signature, digest: null }],
        [{ ...signature, state: 'starter' }],
        [signature, signature],
    ])
        expect(() => signatureAssetExists(assets, digest)).toThrow(
            'conflicting signature asset',
        )
})
