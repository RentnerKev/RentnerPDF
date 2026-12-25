import { createHash } from 'node:crypto'
import type { NpmChannels, PublishedPackage } from './Types/registry.types.ts'
import type {
    ExpectedArtifact,
    RegistrySnapshot,
} from './Types/registry.types.ts'
import { isRecord } from '../lib/runtime.ts'
import { stableVersion } from './identity.ts'
import { releasePackageNames } from '../../../scripts/package-targets.ts'
import { maxTarballBytes } from './packages.ts'
import { releaseProvenanceBundle } from './provenance.ts'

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
    if (!releasePackageNames.includes(name))
        throw new Error('Unexpected public registry package identity')
    return name.replaceAll('/', '%2F')
}

export function registryVersion(version: string): string {
    const parts = stableVersion(`v${version}`).split('.').map(Number)
    if (parts.some((part) => !Number.isSafeInteger(part)))
        throw new Error('Registry version exceeds SemVer numeric limits')
    return parts.join('.')
}

function tarballUrl(name: string, version: string): string {
    registryPackagePath(name)
    return `https://registry.npmjs.org/${name}/-/${name.split('/')[1]}-${registryVersion(version)}.tgz`
}

export async function publicTarballAvailable(
    expected: ExpectedArtifact,
): Promise<boolean> {
    const response = await fetch(tarballUrl(expected.name, expected.version), {
        headers: { 'Cache-Control': 'no-cache' },
        redirect: 'error',
        signal: AbortSignal.timeout(90_000),
    })
    if (response.status === 404) return false
    if (!response.ok || !response.body)
        throw new Error('Public npm tarball download failed')
    const hash = createHash('sha512')
    await consumeBody(response.body, maxTarballBytes, (chunk) =>
        hash.update(chunk),
    )
    if (`sha512-${hash.digest('base64')}` !== expected.integrity)
        throw new Error(
            'Public npm tarball bytes differ from the tested artifact',
        )
    return true
}

async function consumeBody(
    body: ReadableStream<Uint8Array>,
    limit: number,
    consume: (chunk: Uint8Array) => void,
): Promise<void> {
    const reader = body.getReader()
    let bytes = 0
    while (true) {
        // eslint-disable-next-line no-await-in-loop -- consume one bounded download in order
        const { done, value } = await reader.read()
        if (done) break
        bytes += value.byteLength
        if (bytes > limit) {
            // eslint-disable-next-line no-await-in-loop -- discard the rest of the response
            await reader.cancel()
            throw new Error(
                'Public npm registry response exceeds the release size limit',
            )
        }
        consume(value)
    }
}

export async function publicProvenanceAvailable(
    expected: ExpectedArtifact,
    commit: string,
): Promise<boolean> {
    return !!(await readPublicProvenance(expected, commit))
}

export async function readPublicProvenance(
    expected: ExpectedArtifact,
    commit: string,
): Promise<Record<string, unknown> | undefined> {
    const response = await registryResponse(
        `https://registry.npmjs.org/-/npm/v1/attestations/${registryPackagePath(expected.name)}@${registryVersion(expected.version)}`,
    )
    if (response.status === 404) return undefined
    if (!response.ok || !response.body)
        throw new Error('Public npm provenance download failed')
    const chunks: Uint8Array[] = []
    await consumeBody(response.body, 1024 * 1024, (chunk) => chunks.push(chunk))
    const document: unknown = JSON.parse(Buffer.concat(chunks).toString('utf8'))
    return releaseProvenanceBundle(document, expected, commit)
}

async function lookupPackage(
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
        typeof value.dist.integrity !== 'string' ||
        value.dist.tarball !== tarballUrl(name, version)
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
    if (response.status === 404)
        throw new Error(
            `Missing public npm package ${name}; complete its maintainer bootstrap before publishing`,
        )
    if (!response.ok) throw new Error('Registry channel lookup failed')
    const value: unknown = await response.json()
    const tags = isRecord(value) ? value['dist-tags'] : undefined
    if (
        !isRecord(value) ||
        value.name !== name ||
        !isRecord(tags) ||
        (tags.latest !== undefined && typeof tags.latest !== 'string')
    )
        throw new Error('Invalid registry channel response')
    if (tags.latest === undefined) {
        const bootstrap =
            typeof tags.bootstrap === 'string' && isRecord(value.versions)
                ? value.versions[registryVersion(tags.bootstrap)]
                : undefined
        if (
            !isRecord(bootstrap) ||
            bootstrap.name !== name ||
            bootstrap.version !== tags.bootstrap
        )
            throw new Error(
                `Missing verified bootstrap tag for npm package ${name}`,
            )
    }
    return { latest: tags.latest }
}

export function assertChannelProgression(
    latest: string | undefined,
    candidate: string,
): void {
    const target = stableVersion(`v${candidate}`).split('.').map(BigInt)
    if (latest === undefined) return
    const current = stableVersion(`v${latest}`).split('.').map(BigInt)
    for (const [index, currentPart] of current.entries()) {
        const targetPart = target[index]
        if (targetPart === undefined)
            throw new Error('Invalid candidate version')
        if (currentPart > targetPart)
            throw new Error(
                'Refusing to move the latest channel to an older version',
            )
        if (currentPart < targetPart) return
    }
}

async function pauseRegistry(milliseconds: number): Promise<void> {
    await new Promise<void>((resolve) => setTimeout(resolve, milliseconds))
}

// npm needed about 9 minutes to show the 64 MB 1.0.1 tarball. The platform batch and
// the main package each get a separate visibility window within the job timeout.
export const registryWaitMilliseconds = 25 * 60_000

export function registryPollDelays(): number[] {
    // Small packages appear within seconds; back off to 30 seconds after that.
    const delays: number[] = []
    let delay = 5_000
    let total = 0
    while (total < registryWaitMilliseconds) {
        const next = Math.min(delay, registryWaitMilliseconds - total)
        delays.push(next)
        total += next
        delay = Math.min(delay * 2, 30_000)
    }
    return delays
}

export async function waitForPublication(
    expected: ExpectedArtifact,
    read: () => Promise<RegistrySnapshot>,
    pause: (milliseconds: number) => Promise<void> = pauseRegistry,
    publishFailure?: unknown,
): Promise<void> {
    const delays = [...registryPollDelays(), undefined]
    let visible = false
    /* eslint-disable no-await-in-loop -- Retry order and delay depend on the preceding registry response. */
    for (const delay of delays) {
        const snapshot = await read()
        // Only missing visibility/channel propagation is retried. A conflicting
        // immutable artifact always fails immediately, including on a retry.
        if (snapshot.published) {
            assertArtifactIdentity(snapshot.published, expected)
            visible = true
        }
        assertChannelProgression(snapshot.latest, expected.version)
        if (
            snapshot.published &&
            snapshot.latest === expected.version &&
            snapshot.available
        )
            return
        if (delay !== undefined) await pause(delay)
    }
    /* eslint-enable no-await-in-loop */
    // Without the verified artifact on npm, the failed publish remains the cause.
    if (publishFailure !== undefined && !visible) throw publishFailure
    throw new Error(
        'Published artifact/latest channel did not become visible in time',
    )
}

export async function readPublication(
    expected: ExpectedArtifact,
    commit: string,
): Promise<RegistrySnapshot> {
    const [published, { latest }] = await Promise.all([
        lookupPackage(expected.name, expected.version),
        lookupChannels(expected.name),
    ])
    if (published) assertArtifactIdentity(published, expected)
    assertChannelProgression(latest, expected.version)
    const available =
        !!published &&
        (await publicProvenanceAvailable(expected, commit)) &&
        latest === expected.version &&
        (await publicTarballAvailable(expected))
    return { published, latest, available }
}

export async function publishAndVerify(
    expected: ExpectedArtifact,
    publish: () => void | Promise<void>,
    read: () => Promise<RegistrySnapshot>,
    pause: (milliseconds: number) => Promise<void> = pauseRegistry,
): Promise<void> {
    try {
        await publish()
    } catch (failure) {
        // A rerun can reach this point while npm still processes the upload of
        // an earlier attempt. Only the exact verified artifact and the latest
        // channel turn this into success; otherwise the publish failure stands.
        console.log(
            `npm publish failed; checking npm for an accepted upload of ${expected.name}@${expected.version}`,
        )
        await waitForPublication(expected, read, pause, failure)
        return
    }
    await waitForPublication(expected, read, pause)
}
