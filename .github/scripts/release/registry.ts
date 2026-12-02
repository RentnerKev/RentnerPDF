import type { NpmChannels, PublishedPackage } from './Types/registry.types.ts'
import type {
    ExpectedArtifact,
    RegistrySnapshot,
} from './Types/registry.types.ts'
import { isRecord } from '../lib/runtime.ts'
import { stableVersion } from './identity.ts'
import { releasePackageNames } from './packages.ts'

async function registryResponse(
    url: string,
    accept = 'application/json',
): Promise<Response> {
    return fetch(url, {
        headers: { 'Cache-Control': 'no-cache', Accept: accept },
        signal: AbortSignal.timeout(10_000),
        redirect: 'error',
    })
}

export function registryPackagePath(name: string): string {
    // Only public identities owned by this package suite can leave the runner.
    // File/event contents are never interpolated as an arbitrary registry path.
    if (!releasePackageNames().includes(name))
        throw new Error('Unexpected public registry package identity')
    return name.replaceAll('/', '%2F')
}

export function registryVersion(version: string): string {
    const parts = stableVersion(`v${version}`).split('.').map(Number)
    if (parts.some((part) => !Number.isSafeInteger(part)))
        throw new Error('Registry version exceeds SemVer numeric limits')
    return parts.join('.')
}

export async function lookupPackage(
    name: string,
    version: string,
): Promise<PublishedPackage | undefined> {
    const response = await registryResponse(
        `https://registry.npmjs.org/${registryPackagePath(name)}/${registryVersion(version)}`,
    )
    if (response.status === 404) return undefined
    if (!response.ok)
        throw new Error('Registry lookup failed; publication is not safe')
    const value: unknown = await response.json()
    if (
        !isRecord(value) ||
        typeof value.name !== 'string' ||
        typeof value.version !== 'string' ||
        !isRecord(value.dist) ||
        typeof value.dist.integrity !== 'string'
    )
        throw new Error('Invalid registry package response')
    return {
        name: value.name,
        version: value.version,
        dist: { integrity: value.dist.integrity },
    }
}

export function assertArtifactIdentity(
    published: PublishedPackage,
    expected: ExpectedArtifact,
): void {
    if (
        published.name !== expected.name ||
        published.version !== expected.version ||
        published.dist?.integrity !== expected.integrity
    ) {
        throw new Error(
            'Published version differs from this verified artifact; refusing collision',
        )
    }
}

export async function lookupChannels(name: string): Promise<NpmChannels> {
    // The standalone dist-tags endpoint can require authentication for a new scope package.
    const response = await registryResponse(
        `https://registry.npmjs.org/${registryPackagePath(name)}`,
        'application/vnd.npm.install-v1+json',
    )
    if (response.status === 404) return {}
    if (!response.ok) throw new Error('Registry channel lookup failed')
    const value: unknown = await response.json()
    const tags = isRecord(value) ? value['dist-tags'] : undefined
    if (
        !isRecord(tags) ||
        (tags.latest !== undefined && typeof tags.latest !== 'string')
    )
        throw new Error('Invalid registry channel response')
    return { latest: tags.latest }
}

export function assertChannelProgression(
    latest: string | undefined,
    candidate: string,
): void {
    const target = stableVersion(`v${candidate}`).split('.').map(BigInt)
    if (latest === undefined) return
    const current = stableVersion(`v${latest}`).split('.').map(BigInt)
    for (let index = 0; index < 3; index++) {
        if (current[index] > target[index])
            throw new Error(
                'Refusing to move the latest channel to an older version',
            )
        if (current[index] < target[index]) return
    }
}

async function pauseRegistry(milliseconds: number): Promise<void> {
    await new Promise<void>((resolve) => setTimeout(resolve, milliseconds))
}

export async function waitForPublication(
    expected: ExpectedArtifact,
    read: () => Promise<RegistrySnapshot>,
    pause: (milliseconds: number) => Promise<void> = pauseRegistry,
): Promise<void> {
    /* eslint-disable no-await-in-loop -- Retry order and delay depend on the preceding registry response. */
    for (let attempt = 0; attempt < 61; attempt++) {
        const snapshot = await read()
        // Only missing visibility/channel propagation is retried. A conflicting
        // immutable artifact always fails immediately, including on a retry.
        if (snapshot.published)
            assertArtifactIdentity(snapshot.published, expected)
        assertChannelProgression(snapshot.latest, expected.version)
        if (snapshot.published && snapshot.latest === expected.version) return
        if (attempt < 60) await pause(5_000)
    }
    /* eslint-enable no-await-in-loop */
    throw new Error(
        'Published artifact/latest channel did not become visible in time',
    )
}

export async function verifyPublication(
    expected: ExpectedArtifact,
): Promise<void> {
    await waitForPublication(expected, async () => {
        const published = await lookupPackage(expected.name, expected.version)
        const { latest } = await lookupChannels(expected.name)
        return { published, latest }
    })
}
