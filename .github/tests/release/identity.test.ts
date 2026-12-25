import { expect, test } from 'bun:test'
import {
    stableVersion,
    validRelease,
    verifyNpmRelease,
} from '../../scripts/release/identity.ts'
import { checkedPackedArtifact } from '../../scripts/release/packages.ts'
import type {
    ReleaseCheckoutOperations,
    ReleaseMetadata,
    SelectedRelease,
} from '../../scripts/release/Types/release.types.ts'

const commit = 'a'.repeat(40)
const otherCommit = 'b'.repeat(40)

function fixture(version = '2.0.7') {
    const tag = `v${version}`
    const manifest = { name: '@rentnerkev/pdf', version, private: true }
    const selected: SelectedRelease = {
        repository: 'RentnerKev/RentnerPDF',
        tag,
        version,
        release: {
            id: 12,
            tag_name: tag,
            draft: false,
            prerelease: false,
            published_at: '2026-10-07T10:00:00Z',
        },
    }
    const state = {
        head: commit,
        tagCommit: commit,
        remote: `${commit}\trefs/tags/${tag}`,
        ancestor: true,
    }
    const operations: ReleaseCheckoutOperations = {
        select: () => selected,
        packageName: () => '@rentnerkev/pdf',
        command: (program, args) => {
            expect(program).toBe('git')
            if (args[0] === 'rev-parse')
                return args[1] === 'HEAD' ? state.head : state.tagCommit
            if (args[0] === 'show') {
                expect(args[1]).toBe(`${commit}:package.json`)
                return JSON.stringify(manifest)
            }
            if (args[0] === 'fetch') return ''
            if (args[0] === 'merge-base') {
                expect(args).toEqual([
                    'merge-base',
                    '--is-ancestor',
                    commit,
                    'refs/remotes/origin/main',
                ])
                if (!state.ancestor) throw new Error('not a main ancestor')
                return ''
            }
            if (args[0] === 'ls-remote') return state.remote
            throw new Error('Unexpected fixture command')
        },
    }
    return { manifest, selected, state, operations }
}

test('npm release uses the committed package version and original release event commit', () => {
    const input = fixture()
    expect(verifyNpmRelease(commit, input.operations).commit).toBe(commit)
    expect(() => verifyNpmRelease(otherCommit, input.operations)).toThrow(
        'event',
    )
    input.manifest.version = '1.0.0'
    expect(() => verifyNpmRelease(commit, input.operations)).toThrow(
        'committed',
    )
    input.manifest.version = input.selected.version
    input.manifest.private = false
    expect(() => verifyNpmRelease(commit, input.operations)).toThrow('private')
    input.manifest.name = '@rentnerkev/inputs'
    expect(() => verifyNpmRelease(commit, input.operations)).toThrow('identity')
})

test('admits stable npm releases from v1.0.0', () => {
    expect(() =>
        verifyNpmRelease(commit, fixture('1.0.0').operations),
    ).not.toThrow()
    expect(() => verifyNpmRelease(commit, fixture('0.1.1').operations)).toThrow(
        'Trusted Publishing',
    )
})

test.each([
    'draft',
    'prerelease',
    'malformed tag',
    'wrong version',
    'changed release tag',
])('rejects invalid release identity: %s', (reason) => {
    const { selected, operations } = fixture()
    if (reason === 'draft') selected.release.draft = true
    if (reason === 'prerelease') selected.release.prerelease = true
    if (reason === 'malformed tag') selected.tag = 'v02.0.7'
    if (reason === 'wrong version') selected.version = '2.0.8'
    if (reason === 'changed release tag') selected.release.tag_name = 'v2.0.8'
    expect(() => verifyNpmRelease(commit, operations)).toThrow()
})

test.each(['HEAD', 'invalid commit', 'ancestry', 'moved tag', 'missing tag'])(
    'rejects invalid release source: %s',
    (reason) => {
        const { state, operations } = fixture()
        if (reason === 'HEAD') state.head = otherCommit
        if (reason === 'invalid commit') state.tagCommit = 'invalid'
        if (reason === 'ancestry') state.ancestor = false
        if (reason === 'moved tag')
            state.remote = `${otherCommit}\trefs/tags/v2.0.7`
        if (reason === 'missing tag') state.remote = ''
        expect(() => verifyNpmRelease(commit, operations)).toThrow()
    },
)

test('checks an annotated tag against its peeled commit', () => {
    const { state, operations } = fixture()
    state.remote = `${otherCommit}\trefs/tags/v2.0.7\n${commit}\trefs/tags/v2.0.7^{}`
    expect(() => verifyNpmRelease(commit, operations)).not.toThrow()
    state.remote = `${commit}\trefs/tags/v2.0.7\n${otherCommit}\trefs/tags/v2.0.7^{}`
    expect(() => verifyNpmRelease(commit, operations)).toThrow('tag moved')
})

test('checks packed name/version as well as archive inventory before publication', () => {
    const expected = { name: '@rentnerkev/pdf', version: '2.0.7' }
    const pack = {
        ...expected,
        filename: 'rentnerkev-pdf-2.0.7.tgz',
        files: [{ path: 'dist/index.js' }],
    }
    expect(checkedPackedArtifact([pack], expected)).toEqual(pack)
    for (const changed of [
        { ...pack, name: '@rentnerkev/inputs' },
        { ...pack, version: '1.0.0' },
        { ...pack, filename: '../calendar.tgz' },
        { ...pack, filename: 'calendar.json' },
        { ...pack, files: [{ path: 'src/private.ts' }] },
    ])
        expect(() => checkedPackedArtifact([changed], expected)).toThrow()
    expect(() => checkedPackedArtifact([], expected)).toThrow()
    expect(() => checkedPackedArtifact([pack, pack], expected)).toThrow()
})

test('requires exact stable tag syntax and published stable channel identity', () => {
    const release: ReleaseMetadata = {
        id: 12,
        tag_name: 'v2.0.7',
        draft: false,
        prerelease: false,
        published_at: '2026-10-07T10:00:00Z',
    }
    expect(stableVersion('v2.0.7')).toBe('2.0.7')
    for (const invalid of [
        'v02.0.7',
        '2.0.7',
        'v2.0.7-beta.1',
        'v2.0.7\n',
        'v2.0.7;echo nope',
    ])
        expect(() => stableVersion(invalid)).toThrow()
    expect(validRelease(release, 'v2.0.7')).toBe(true)
    expect(validRelease({ ...release, draft: true }, 'v2.0.7')).toBe(false)
    expect(validRelease({ ...release, prerelease: true }, 'v2.0.7')).toBe(false)
    expect(
        validRelease({ ...release, published_at: 'invalid' }, 'v2.0.7'),
    ).toBe(false)
})
