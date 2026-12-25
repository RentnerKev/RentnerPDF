import { expect, spyOn, test } from 'bun:test'
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import {
    assertChannelProgression,
    lookupChannels,
    publishAndVerify,
    registryPackagePath,
    publicTarballAvailable,
    registryPollDelays,
    registryVersion,
    registryWaitMilliseconds,
    waitForPublication,
} from '../../scripts/release/registry.ts'
import { recheckWaitMilliseconds } from '../../scripts/release/workflow-runs.ts'
import type { RegistrySnapshot } from '../../scripts/release/Types/registry.types.ts'

const expected = {
    name: '@rentnerkev/example',
    version: '1.2.3',
    integrity: 'sha512-verified',
}
const published = { ...expected, dist: { integrity: expected.integrity } }
const pollDelays = registryPollDelays()
function sum(values: number[]) {
    return values.reduce((total, value) => total + value, 0)
}
function failPublish() {
    throw new Error('npm command failed')
}

test('requires a downloadable public tarball with the original SHA-512', async () => {
    const bytes = 'release artifact'
    const artifact = {
        ...expected,
        name: '@rentnerkev/pdf-linux-x64-gnu',
        integrity: `sha512-${createHash('sha512').update(bytes).digest('base64')}`,
    }
    const fetch = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(new Response(null, { status: 403 }))
        .mockResolvedValueOnce(new Response('different artifact'))
        .mockResolvedValueOnce(new Response(bytes))
    try {
        expect(await publicTarballAvailable(artifact)).toBe(false)
        await expect(publicTarballAvailable(artifact)).rejects.toThrow(
            'download failed',
        )
        await expect(publicTarballAvailable(artifact)).rejects.toThrow(
            'differ from the tested artifact',
        )
        expect(await publicTarballAvailable(artifact)).toBe(true)
        expect(fetch).toHaveBeenLastCalledWith(
            'https://registry.npmjs.org/@rentnerkev/pdf-linux-x64-gnu/-/pdf-linux-x64-gnu-1.2.3.tgz',
            expect.objectContaining({ redirect: 'error' }),
        )
    } finally {
        fetch.mockRestore()
    }
})

test('limits registry requests to public suite identities and canonical stable versions', () => {
    expect(registryPackagePath('@rentnerkev/pdf')).toBe('@rentnerkev%2Fpdf')
    expect(registryPackagePath('@rentnerkev/pdf-linux-x64-gnu')).toBe(
        '@rentnerkev%2Fpdf-linux-x64-gnu',
    )
    for (const invalid of [
        '@rentnerkev/menu',
        'https://evil.invalid',
        '@rentnerkev/tooltips/secret',
        '@rentnerkev/pdf-darwin-x64',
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

test('requires a public packument and recognizes packages initialized only with a bootstrap tag', async () => {
    const name = '@rentnerkev/pdf'
    const fetch = spyOn(globalThis, 'fetch')
        .mockResolvedValueOnce(new Response(null, { status: 404 }))
        .mockResolvedValueOnce(
            Response.json({
                name,
                'dist-tags': { bootstrap: '0.0.1' },
                versions: { '0.0.1': { name, version: '0.0.1' } },
            }),
        )
        .mockResolvedValueOnce(Response.json({ name, 'dist-tags': {} }))
        .mockResolvedValueOnce(
            Response.json({ name, 'dist-tags': { latest: '1.2.3' } }),
        )
        .mockResolvedValueOnce(new Response(null, { status: 401 }))
    try {
        await expect(lookupChannels(name)).rejects.toThrow(
            `Missing public npm package ${name}`,
        )
        expect(await lookupChannels(name)).toEqual({ latest: undefined })
        await expect(lookupChannels(name)).rejects.toThrow(
            'Missing verified bootstrap tag',
        )
        expect(await lookupChannels(name)).toEqual({ latest: '1.2.3' })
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
        async () => ({ available: true, published, latest: expected.version }),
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
        { available: false, published: undefined, latest: '1.2.2' },
        { available: true, published, latest: '1.2.2' },
        { available: true, published, latest: expected.version },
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
    expect(
        recheckWaitMilliseconds + 2 * registryWaitMilliseconds + 20 * 60_000,
    ).toBeLessThanOrEqual((timeout as number) * 60_000)
})

test('serializes only the publish job, so a newer release never cancels a waiting one', () => {
    interface Concurrency {
        group: string
        'cancel-in-progress': boolean
    }
    interface Job {
        concurrency?: Concurrency
        environment?: string
        permissions?: Record<string, string>
    }
    const workflow = Bun.YAML.parse(
        readFileSync(
            new URL('../../workflows/npm-publish.yml', import.meta.url),
            'utf8',
        ),
    ) as {
        permissions: Record<string, string>
        concurrency: Concurrency
        jobs: Record<string, Job>
    }
    // GitHub keeps one waiting run per group and cancels it when another joins.
    expect(workflow.concurrency).toEqual({
        group: 'npm-publish-${{ github.repository }}-${{ github.event.release.tag_name }}',
        'cancel-in-progress': false,
    })
    const { publish, ...others } = workflow.jobs
    expect(publish?.concurrency).toEqual({
        group: 'npm-publish-${{ github.repository }}-latest',
        'cancel-in-progress': false,
    })
    for (const job of Object.values(others))
        expect(job.concurrency).toBeUndefined()
    // Only the publish job gets a write permission.
    expect(workflow.permissions).toEqual({ contents: 'read' })
    expect(publish?.environment).toBe('npm-publish')
    expect(publish?.permissions).toEqual({
        actions: 'read',
        contents: 'read',
        'id-token': 'write',
    })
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
                    available: false,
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
                return {
                    available: false,
                    published: undefined,
                    latest: undefined,
                }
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
        { available: false, published: undefined, latest: '1.2.2' },
        { available: true, published, latest: expected.version },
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
        { available: false, published: undefined, latest: '1.2.2' },
        { available: false, published: undefined, latest: '1.2.2' },
        { available: true, published, latest: '1.2.2' },
        { available: true, published, latest: expected.version },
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
                    return {
                        available: false,
                        published: undefined,
                        latest: '1.2.2',
                    }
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
                    available: false,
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
                async () => ({
                    available: false,
                    published: undefined,
                    latest: '1.2.4',
                }),
                async () => {},
            ),
        ).rejects.toThrow('older version')

        // The exact artifact is visible, but npm never moves latest to it.
        await expect(
            publishAndVerify(
                expected,
                failPublish,
                async () => ({ available: true, published, latest: '1.2.2' }),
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
