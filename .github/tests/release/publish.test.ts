import { expect, test } from 'bun:test'
import {
    npmPackageName,
    releasePackageNames,
} from '../../../scripts/package-targets.ts'
import { publishRelease } from '../../scripts/release/publish.ts'
import type {
    ExpectedArtifact,
    RegistrySnapshot,
} from '../../scripts/release/Types/registry.types.ts'

const packages = releasePackageNames.map((name) => ({
    name,
    version: '1.2.3',
    integrity: `sha512-tested-${name}`,
    tarball: `${name}.tgz`,
}))
const platform = packages[1]!
const main = packages[0]!

function accepted(artifact: ExpectedArtifact): RegistrySnapshot {
    return {
        published: {
            name: artifact.name,
            version: artifact.version,
            dist: { integrity: artifact.integrity },
        },
        latest: artifact.version,
        available: true,
    }
}

function registry() {
    const uploads: string[] = []
    const trusted = new Set<string>()
    const visible = new Map<string, RegistrySnapshot>()
    let sourceChecks = 0
    const operations = {
        read: async (artifact: ExpectedArtifact) =>
            visible.get(artifact.name) ?? {
                available: false,
                published: undefined,
                latest: undefined,
            },
        trust: async (name: string) => {
            trusted.add(name)
        },
        verifySource: () => {
            sourceChecks++
        },
        publish: (artifact: ExpectedArtifact) => {
            expect(trusted.size).toBe(7)
            expect(sourceChecks).toBeGreaterThan(0)
            if (artifact.name === npmPackageName)
                expect(
                    packages
                        .slice(1)
                        .every((pkg) => visible.get(pkg.name)?.available),
                ).toBe(true)
            uploads.push(artifact.name)
            visible.set(artifact.name, accepted(artifact))
        },
        pause: async () => {},
    }
    return { uploads, visible, operations }
}

test('retries the seven original artifacts, skipping visible platforms and the verified main', async () => {
    const reg = registry()
    reg.visible.set(platform.name, accepted(platform))
    await publishRelease(packages.toReversed(), reg.operations)
    expect(reg.uploads).toHaveLength(6)
    expect(reg.uploads).not.toContain(platform.name)
    expect(reg.uploads.at(-1)).toBe(npmPackageName)
    reg.uploads.length = 0
    await publishRelease(packages, reg.operations)
    expect(reg.uploads).toEqual([])
})

test('incomplete artifact set, missing OIDC grant, existing collision or newer main prevent every upload', async () => {
    const reg = registry()
    await expect(
        publishRelease(packages.slice(1), reg.operations),
    ).rejects.toThrow('all six')
    await expect(
        publishRelease(packages, {
            ...reg.operations,
            trust: async (name) => {
                if (name === platform.name) throw new Error('grant missing')
            },
        }),
    ).rejects.toThrow('grant missing')
    reg.visible.set(
        platform.name,
        accepted({ ...platform, integrity: 'different' }),
    )
    await expect(publishRelease(packages, reg.operations)).rejects.toThrow(
        'collision',
    )
    reg.visible.clear()
    reg.visible.set(main.name, {
        available: false,
        published: undefined,
        latest: '9.0.0',
    })
    await expect(publishRelease(packages, reg.operations)).rejects.toThrow(
        'older',
    )
    expect(reg.uploads).toEqual([])
})

test('keeps main unpublished until every platform is downloadable with its version and channel', async () => {
    const reg = registry()
    await expect(
        publishRelease(packages, {
            ...reg.operations,
            read: async (artifact) => {
                const snapshot = await reg.operations.read(artifact)
                return {
                    ...snapshot,
                    available:
                        artifact.name === platform.name
                            ? false
                            : snapshot.available,
                }
            },
        }),
    ).rejects.toThrow('did not become visible')
    expect(reg.uploads).not.toContain(npmPackageName)
    expect(reg.visible.size).toBe(6)
    const previous = [...reg.uploads]
    await publishRelease(packages, reg.operations)
    expect(reg.uploads).toEqual([...previous, npmPackageName])
})

test('rechecks native visibility after the last upload and before the main package', async () => {
    const reg = registry()
    let visibleReads = 0
    await expect(
        publishRelease(packages, {
            ...reg.operations,
            read: async (artifact) => {
                const snapshot = await reg.operations.read(artifact)
                if (
                    artifact.name === platform.name &&
                    snapshot.available &&
                    ++visibleReads === 2
                )
                    return { ...snapshot, available: false }
                return snapshot
            },
        }),
    ).rejects.toThrow('unavailable before main publication')
    expect(reg.uploads).toHaveLength(6)
    expect(reg.uploads).not.toContain(npmPackageName)
})
