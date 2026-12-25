import { expect, test } from 'bun:test'
import { updateLevel } from '../../scripts/security/classify-update.ts'

test('never grants eligibility for missing maintainer evidence or non-SemVer updates', () => {
    expect(updateLevel('false', 'version-update:semver-patch')).toBe('patch')
    expect(updateLevel('false', 'version-update:semver-minor')).toBe('minor')
    expect(updateLevel(undefined, 'version-update:semver-patch')).toBe('')
    expect(updateLevel('true', 'version-update:semver-patch')).toBe('')
    expect(updateLevel('false', 'version-update:semver-major')).toBe('')
    expect(updateLevel('false', 'version-update:lockfile')).toBe('')
})
