import { createHash } from 'node:crypto'
import { setTimeout as pause } from 'node:timers/promises'
import { command, isRecord, parseJson, requiredEnv } from '../lib/runtime.ts'
import type { ExpectedArtifact } from './Types/registry.types.ts'

interface StagedPackage {
    id: string
    packageName: string
    version: string
    tag: string
}

function isStageId(value: unknown): value is string {
    return (
        typeof value === 'string' &&
        /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(value)
    )
}

function isStagedPackages(value: unknown): value is StagedPackage[] {
    return (
        Array.isArray(value) &&
        value.every(
            (stage: unknown) =>
                isRecord(stage) &&
                isStageId(stage.id) &&
                typeof stage.packageName === 'string' &&
                typeof stage.version === 'string' &&
                typeof stage.tag === 'string',
        )
    )
}

export function publishedStageId(
    response: Record<string, unknown>,
    artifact: ExpectedArtifact,
): string {
    const entry = response[artifact.name]
    const result = isRecord(entry) ? entry : response
    if (
        !isStageId(result.stageId) ||
        result.name !== artifact.name ||
        result.version !== artifact.version ||
        result.integrity !== artifact.integrity
    )
        throw new Error(
            'npm staging response does not match the verified tarball',
        )
    return result.stageId
}

export async function verifyStagedTarball(
    integrity: string,
    read: () => Promise<Response>,
    wait: (milliseconds: number) => Promise<void> = pause,
): Promise<void> {
    // npm may accept a stage before its tarball endpoint can serve the bytes.
    let response = await read()
    /* eslint-disable no-await-in-loop -- Retry only the read of the same staged tarball. */
    for (let retries = 36; !response.ok || !response.body; retries--) {
        await response.body?.cancel()
        if (retries === 0)
            throw new Error(
                `Cannot read staged npm tarball (HTTP ${response.status})`,
            )
        await wait(5_000)
        response = await read()
    }
    /* eslint-enable no-await-in-loop */
    const digest = createHash('sha512')
    const stream = response.body.getReader()
    let bytes = 0
    while (true) {
        // oxlint-disable-next-line no-await-in-loop -- Stream the staged tarball and bound its size.
        const { done, value } = await stream.read()
        if (done) break
        bytes += value.byteLength
        if (bytes > 64 * 1024 * 1024) {
            // oxlint-disable-next-line no-await-in-loop -- Close an oversized response before failing.
            await stream.cancel()
            throw new Error('Staged npm tarball exceeds the size limit')
        }
        digest.update(value)
    }
    if (`sha512-${digest.digest('base64')}` !== integrity)
        throw new Error('Staged npm version differs from the verified tarball')
}

export async function stagePackage(
    artifact: ExpectedArtifact & { tarball: string },
): Promise<void> {
    const registry = '--registry=https://registry.npmjs.org'
    const pending = parseJson(
        command('npm', ['stage', 'list', artifact.name, '--json', registry]),
        isStagedPackages,
    ).filter(
        (stage) =>
            stage.packageName === artifact.name &&
            stage.version === artifact.version,
    )
    if (
        pending.length > 1 ||
        (pending.length === 1 && pending[0].tag !== 'latest')
    )
        throw new Error('An ambiguous or conflicting npm stage already exists')

    let id = pending[0]?.id
    if (!id) {
        console.log(`Staging ${artifact.name}@${artifact.version} on npm`)
        const response = parseJson(
            command('npm', [
                'stage',
                'publish',
                artifact.tarball,
                '--access=public',
                '--tag=latest',
                '--ignore-scripts',
                '--json',
                registry,
            ]),
            isRecord,
        )
        id = publishedStageId(response, artifact)
    }
    console.log(`Checking tarball for stage ${id} of ${artifact.name}`)
    // The same tarball endpoint used by npm stage download, with no files on disk.
    await verifyStagedTarball(artifact.integrity, () =>
        fetch(`https://registry.npmjs.org/-/stage/${id}/tarball`, {
            headers: {
                Authorization: `Bearer ${requiredEnv('NODE_AUTH_TOKEN')}`,
            },
            redirect: 'error',
            signal: AbortSignal.timeout(30_000),
        }),
    )
    console.log(
        `Verified stage ${id} for ${artifact.name}@${artifact.version} (${artifact.integrity})`,
    )
}
