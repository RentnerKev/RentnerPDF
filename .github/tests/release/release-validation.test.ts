import { expect, test } from 'bun:test'
import {
    isReleaseEvent,
    isReleaseMetadata,
} from '../../scripts/release/release-validation.ts'

const release = {
    id: 12,
    tag_name: 'v2.0.7',
    draft: false,
    prerelease: false,
    published_at: '2026-10-07T10:00:00Z',
}

test('requires a valid release event before publication', () => {
    expect(isReleaseMetadata(release)).toBe(true)
    expect(isReleaseEvent({ release })).toBe(true)
    for (const value of [
        null,
        [],
        {},
        { ...release, id: 0 },
        { ...release, tag_name: 1 },
        { ...release, prerelease: 'false' },
        { ...release, published_at: null },
    ])
        expect(isReleaseMetadata(value)).toBe(false)
    expect(isReleaseEvent({ inputs: { tag: 'v2.0.7' } })).toBe(false)
    expect(isReleaseEvent({ release: {} })).toBe(false)
})
