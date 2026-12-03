import { expect, spyOn, test } from 'bun:test'
import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import {
    assertChannelProgression,
    lookupChannels,
    publishAndVerify,
    registryPackagePath,
    registryPollDelays,
    registryVersion,
    registryWaitMilliseconds,
    waitForPublication,
} from '../../scripts/release/registry.ts'
import type { RegistrySnapshot } from '../../scripts/release/Types/registry.types.ts'
import { artifactIntegrity } from '../../scripts/release/artifacts.ts'
import {
    publishedStageId,
    verifyStagedTarball,
} from '../../scripts/release/stage.ts'

const expected = {
    name: '@rentnerkev/example',
    version: '1.2.3',
    integrity: 'sha512-verified',
}
const published = { ...expected, dist: { integrity: expected.integrity } }
const pollDelays = registryPollDelays()
const sum = (values: number[]) =>
    values.reduce((total, value) => total + value, 0)
const failPublish = () => {
    throw new Error('npm command failed')
}

test('only accepts an npm stage ID paired with the verified tarball', () => {
    const stage = {
        ...expected,
        stageId: '01234567-89ab-cdef-0123-456789abcdef',
    }
    expect(publishedStageId(stage, expected)).toBe(stage.stageId)
    expect(publishedStageId({ [expected.name]: stage }, expected)).toBe(
        stage.stageId,
    )
    expect(() =>
        publishedStageId({ ...stage, integrity: 'sha512-different' }, expected),
    ).toThrow('verified tarball')
})

test('waits for a staged tarball and checks its SHA-512 once available', async () => {
    const tarball = Buffer.from('tested tarball')
    const integrity = artifactIntegrity(tarball)
    let reads = 0
    const delays: number[] = []
    const wait = async (milliseconds: number) => {
        delays.push(milliseconds)
    }
    await verifyStagedTarball(
        integrity,
        async () =>
            ++reads === 1
                ? new Response('Not ready', { status: 404 })
                : new Response(tarball),
        wait,
    )
    expect(delays).toEqual([5_000])
    await expect(
        verifyStagedTarball(
            integrity,
            async () => new Response('different bytes'),
            wait,
        ),
    ).rejects.toThrow('differs from the verified tarball')
    expect(delays).toHaveLength(1)
})

test('reports the HTTP status when staged bytes remain unavailable', async () => {
    let reads = 0
    await expect(
        verifyStagedTarball(
            expected.integrity,
            async () => {
                reads++
                return new Response(null, { status: 403 })
            },
            async () => {},
        ),
    ).rejects.toThrow('HTTP 403')
    expect(reads).toBe(37)
})

test('limits registry requests to public suite identities and canonical stable versions', () => {
    expect(registryPackagePath('@rentnerkev/pdf')).toBe('@rentnerkev%2Fpdf')
    for (const invalid of [
        '@rentnerkev/menu',
        'https://evil.invalid',
        '@rentnerkev/tooltips/secret',
        '@rentnerkev/pdf-darwin-x64',
        '@rentnerkev/pdf-linux-x64-gnu',
        '@rentnerkev/pdf-wasm',
        '@other/package',
    ]) {
        expect(() => registryPackagePath(invalid)).toThrow(
            'Unexpected public registry',
        )
    }
    expect(registryVersion('2.0.7')).toBe('2.0.7')
    for (const invalid of [
        '2.0.7?secret=token',
        '02.0.7',
        '2.0.7-beta',
        '9007199254740992.0.0',
    ]) {
        expect(() => registryVersion(invalid)).toThrow()
    }
})

test('reads public package metadata for absent, staged, and published scoped packages', async () => {
    const fetch = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(
            Response.json({ 'dist-tags': { latest: '0.0.0-stage' } }),
        )
        .mockResolvedValueOnce(
            Response.json({ 'dist-tags': { latest: '0.1.0' } }),
        )
        .mockResolvedValueOnce(new Response(null, { status: 401 }))
    const name = '@rentnerkev/pdf'
    try {
        expect(await lookupChannels(name)).toEqual({})
        expect(await lookupChannels(name)).toEqual({ latest: '0.0.0-stage' })
        expect(await lookupChannels(name)).toEqual({ latest: '0.1.0' })
        await expect(lookupChannels(name)).rejects.toThrow(
            'Registry channel lookup failed',
        )
        expect(fetch).toHaveBeenLastCalledWith(
            'https://registry.npmjs.org/@rentnerkev%2Fpdf',
            expect.objectContaining({
                headers: {
                    'Cache-Control': 'no-cache',
                    Accept: 'application/vnd.npm.install-v1+json',
                },
            }),
        )
    } finally {
        fetch.mockRestore()
    }
})

test('allows stable forward/equal publication and refuses channel rollback', () => {
    for (const current of [undefined, '1.2.2', '1.2.3', '1.1.99', '0.99.99']) {
        expect(() =>
            assertChannelProgression(current, expected.version),
        ).not.toThrow()
    }
    for (const current of ['1.2.4', '1.3.0', '2.0.0']) {
        expect(() =>
            assertChannelProgression(current, expected.version),
        ).toThrow('older version')
    }
    expect(() =>
        assertChannelProgression('1.2.3-beta.1', expected.version),
    ).toThrow('stable')
})

test('accepts the exact visible artifact and channel without waiting', async () => {
    let pauses = 0
    await waitForPublication(
        expected,
        async () => ({ published, latest: expected.version }),
        async () => {
            pauses++
        },
    )
    expect(pauses).toBe(0)
})

function readSnapshot(
    snapshots: readonly RegistrySnapshot[],
    index: number,
): RegistrySnapshot {
    const snapshot = snapshots[index]
    assert.ok(snapshot, 'Unexpected registry read after the last snapshot')
    return snapshot
}

test('waits for version visibility and then channel propagation', async () => {
    const snapshots: RegistrySnapshot[] = [
        { published: undefined, latest: '1.2.2' },
        { published, latest: '1.2.2' },
        { published, latest: expected.version },
    ]
    let reads = 0
    const pauses: number[] = []
    await waitForPublication(
        expected,
        async () => readSnapshot(snapshots, reads++),
        async (milliseconds) => {
            pauses.push(milliseconds)
        },
    )
    expect(reads).toBe(3)
    expect(pauses).toEqual([5_000, 10_000])
})

test('backs off to 30 seconds within a 25-minute visibility budget', () => {
    expect(registryWaitMilliseconds).toBe(25 * 60_000)
    expect(pollDelays.slice(0, 4)).toEqual([5_000, 10_000, 20_000, 30_000])
    expect(Math.max(...pollDelays)).toBe(30_000)
    expect(pollDelays.every((delay) => delay > 0)).toBe(true)
    expect(sum(pollDelays)).toBe(registryWaitMilliseconds)
})

test('keeps the visibility budget well inside the publish job timeout', () => {
    const workflow: unknown = Bun.YAML.parse(
        readFileSync(
            new URL('../../workflows/npm-publish.yml', import.meta.url),
            'utf8',
        ),
    )
    const timeout = (workflow as { jobs: { publish: Record<string, unknown> } })
        .jobs.publish['timeout-minutes']
    expect(typeof timeout).toBe('number')
    // Setup, the provenance upload and the polling requests need the rest.
    expect(registryWaitMilliseconds + 20 * 60_000).toBeLessThanOrEqual(
        (timeout as number) * 60_000,
    )
})

test('rejects a conflicting immutable artifact immediately after an absent lookup', async () => {
    let reads = 0
    let pauses = 0
    await expect(
        waitForPublication(
            expected,
            async () => {
                reads++
                return {
                    published:
                        reads === 1
                            ? undefined
                            : {
                                  ...published,
                                  dist: { integrity: 'sha512-conflict' },
                              },
                    latest: expected.version,
                }
            },
            async () => {
                pauses++
            },
        ),
    ).rejects.toThrow('refusing collision')
    expect(reads).toBe(2)
    expect(pauses).toBe(1)
})

test('bounds absent registry visibility without accepting a false success', async () => {
    let reads = 0
    const pauses: number[] = []
    await expect(
        waitForPublication(
            expected,
            async () => {
                reads++
                return { published: undefined, latest: undefined }
            },
            async (milliseconds) => {
                pauses.push(milliseconds)
            },
        ),
    ).rejects.toThrow('did not become visible')
    expect(reads).toBe(pollDelays.length + 1)
    expect(pauses).toEqual(pollDelays)
})

test('publishes once and waits for the exact artifact and channel', async () => {
    const log = spyOn(console, 'log').mockImplementation(() => {})
    const snapshots: RegistrySnapshot[] = [
        { published: undefined, latest: '1.2.2' },
        { published, latest: expected.version },
    ]
    let publishes = 0
    let reads = 0
    try {
        await publishAndVerify(
            expected,
            () => {
                publishes++
            },
            async () => readSnapshot(snapshots, reads++),
            async () => {},
        )
        expect(publishes).toBe(1)
        expect(reads).toBe(2)
        expect(log).not.toHaveBeenCalled()
    } finally {
        log.mockRestore()
    }
})

test('accepts an earlier upload that npm shows only after a failed rerun publish', async () => {
    const log = spyOn(console, 'log').mockImplementation(() => {})
    // A rerun sees 404 before publishing, but npm already holds the version.
    const snapshots: RegistrySnapshot[] = [
        { published: undefined, latest: '1.2.2' },
        { published: undefined, latest: '1.2.2' },
        { published, latest: '1.2.2' },
        { published, latest: expected.version },
    ]
    let publishes = 0
    let reads = 0
    const pauses: number[] = []
    try {
        await publishAndVerify(
            expected,
            () => {
                publishes++
                throw new Error('npm command failed: token=secret')
            },
            async () => readSnapshot(snapshots, reads++),
            async (milliseconds) => {
                pauses.push(milliseconds)
            },
        )
        expect(publishes).toBe(1)
        expect(reads).toBe(4)
        expect(pauses).toEqual(pollDelays.slice(0, 3))
        expect(log).toHaveBeenCalledTimes(1)
        // Only the fixed notice is printed, never the npm failure itself.
        expect(log.mock.calls[0]).toEqual([
            'npm publish failed; checking npm for an accepted upload of @rentnerkev/example@1.2.3',
        ])
    } finally {
        log.mockRestore()
    }
})

test('reports the publish failure when no accepted upload appears', async () => {
    const log = spyOn(console, 'log').mockImplementation(() => {})
    const failure = new Error('npm command failed')
    let reads = 0
    const pauses: number[] = []
    try {
        await expect(
            publishAndVerify(
                expected,
                () => {
                    throw failure
                },
                async () => {
                    reads++
                    return { published: undefined, latest: '1.2.2' }
                },
                async (milliseconds) => {
                    pauses.push(milliseconds)
                },
            ),
        ).rejects.toBe(failure)
        expect(reads).toBe(pollDelays.length + 1)
        expect(sum(pauses)).toBe(registryWaitMilliseconds)
    } finally {
        log.mockRestore()
    }
})

test('keeps the collision and channel checks after a failed publish', async () => {
    const log = spyOn(console, 'log').mockImplementation(() => {})
    const conflict = {
        ...published,
        dist: { integrity: 'sha512-conflict' },
    }
    try {
        let reads = 0
        await expect(
            publishAndVerify(
                expected,
                failPublish,
                async () => ({
                    published: ++reads === 1 ? undefined : conflict,
                    latest: '1.2.2',
                }),
                async () => {},
            ),
        ).rejects.toThrow('refusing collision')
        expect(reads).toBe(2)

        await expect(
            publishAndVerify(
                expected,
                failPublish,
                async () => ({ published: undefined, latest: '1.2.4' }),
                async () => {},
            ),
        ).rejects.toThrow('older version')

        // The exact artifact is visible, but npm never moves latest to it.
        await expect(
            publishAndVerify(
                expected,
                failPublish,
                async () => ({ published, latest: '1.2.2' }),
                async () => {},
            ),
        ).rejects.toThrow('did not become visible in time')
    } finally {
        log.mockRestore()
    }
})

test('does not reinterpret registry errors as an absent version', async () => {
    let pauses = 0
    await expect(
        waitForPublication(
            expected,
            async () => {
                throw new Error('Registry unavailable')
            },
            async () => {
                pauses++
            },
        ),
    ).rejects.toThrow('Registry unavailable')
    expect(pauses).toBe(0)
})
