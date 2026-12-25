import { expect, test } from 'bun:test'
import { previousStableTag } from '../../scripts/ci/benchmark-baseline.ts'

function release(
    tag_name: string,
    override: Partial<{
        draft: boolean
        prerelease: boolean
        published_at: string | null
    }> = {},
) {
    return {
        id: 1,
        tag_name,
        draft: false,
        prerelease: false,
        published_at: '2026-07-14T00:00:00Z',
        ...override,
    }
}

test('selects by numeric version across all release pages', () => {
    expect(
        previousStableTag('1.12.0', [
            [release('v1.9.9'), release('v1.2.0')],
            [release('v1.10.0'), release('v1.3.2')],
        ]),
    ).toBe('v1.10.0')
})

test('skips the candidate after publishing, newer releases, and unstable releases', () => {
    expect(
        previousStableTag('1.2.0', [
            [
                release('v1.2.0'),
                release('v1.3.0'),
                release('v1.1.9-rc.1'),
                release('v1.1.8', { prerelease: true }),
                release('v1.1.7', { draft: true }),
                release('v1.1.6', { published_at: null }),
                release('v01.1.5'),
                release('v1.1.4'),
            ],
        ]),
    ).toBe('v1.1.4')
})

test('fails when there is no preceding release', () => {
    expect(() => previousStableTag('1.0.0', [[release('v1.0.0')]])).toThrow(
        'No published stable release precedes v1.0.0',
    )
})
