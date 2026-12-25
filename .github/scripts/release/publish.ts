import { resolve } from 'node:path'
import { isMain, requiredEnv } from '../lib/runtime.ts'
import { verifyReleaseArtifacts } from './artifacts.ts'
import { verifyNpmRelease } from './identity.ts'
import {
    npmPackageName,
    releasePackageNames,
} from '../../../scripts/package-targets.ts'
import {
    assertArtifactIdentity,
    assertChannelProgression,
    publishAndVerify,
    readPublication,
    waitForPublication,
} from './registry.ts'
import { verifyTrustedPublisher } from './trusted-publisher.ts'
import type {
    ExpectedArtifact,
    ReleaseArtifact,
    RegistrySnapshot,
} from './Types/registry.types.ts'

interface PublishOperations {
    read: (artifact: ExpectedArtifact) => Promise<RegistrySnapshot>
    trust: (name: string) => Promise<void>
    verifySource: () => void
    publish: (artifact: ReleaseArtifact) => void | Promise<void>
    pause?: (milliseconds: number) => Promise<void>
}

export async function publishRelease(
    packages: readonly ReleaseArtifact[],
    operations: PublishOperations,
): Promise<void> {
    const main = packages.find(({ name }) => name === npmPackageName)
    if (
        !main ||
        packages.length !== releasePackageNames.length ||
        !releasePackageNames.every((name) =>
            packages.some(
                (pkg) => pkg.name === name && pkg.version === main.version,
            ),
        )
    )
        throw new Error(
            'Expected the verified main package and all six platforms at one version',
        )

    async function check(artifact: ReleaseArtifact) {
        const snapshot = await operations.read(artifact)
        if (snapshot.published)
            assertArtifactIdentity(snapshot.published, artifact)
        assertChannelProgression(snapshot.latest, artifact.version)
        return snapshot
    }
    // Complete registry and OIDC checks for the entire release before the first upload.
    await Promise.all(packages.map(check))
    await Promise.all(
        packages.map((artifact) => operations.trust(artifact.name)),
    )

    async function publish(artifact: ReleaseArtifact) {
        function read() {
            return check(artifact)
        }
        const snapshot = await read()
        if (snapshot.published) {
            if (snapshot.latest !== artifact.version || !snapshot.available)
                await waitForPublication(artifact, read, operations.pause)
        } else {
            await publishAndVerify(
                artifact,
                () => operations.publish(artifact),
                read,
                operations.pause,
            )
        }
        console.log(`Verified ${artifact.name}@${artifact.version} on npm`)
    }

    // Native uploads share a visibility window. Every platform must be downloadable
    // under its exact release version before npm can expose the new main package.
    const platforms = packages.filter(({ name }) => name !== npmPackageName)
    operations.verifySource()
    await Promise.all(platforms.map(publish))
    await Promise.all(
        platforms.map(async (artifact) => {
            const snapshot = await check(artifact)
            if (
                !snapshot.published ||
                snapshot.latest !== artifact.version ||
                !snapshot.available
            )
                throw new Error(
                    `Platform package unavailable before main publication: ${artifact.name}`,
                )
        }),
    )
    operations.verifySource()
    await publish(main)
}

if (isMain(import.meta.url)) {
    const eventCommit = requiredEnv('GITHUB_SHA')
    const source = verifyNpmRelease(eventCommit)
    if (process.env.NODE_AUTH_TOKEN || process.env.NPM_TOKEN)
        throw new Error(
            'Trusted publishing requires a token-free npm environment',
        )
    const packages = verifyReleaseArtifacts(
        resolve('packages'),
        source.commit,
        source.manifest,
    )
    const oidc = {
        requestUrl: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_URL'),
        requestToken: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_TOKEN'),
    }
    await publishRelease(packages, {
        read: (artifact) => readPublication(artifact, source.commit),
        trust: (name) => verifyTrustedPublisher(name, oidc),
        verifySource: () => {
            const fresh = verifyNpmRelease(eventCommit)
            if (
                fresh.commit !== source.commit ||
                fresh.release.id !== source.release.id
            )
                throw new Error('GitHub release changed before publication')
        },
        publish: async (artifact) => {
            // npm handles OIDC and provenance. Keep its credentials and response
            // out of logs, and let sibling packages poll while this upload runs.
            const result = await Bun.spawn(
                [
                    'npm',
                    'publish',
                    artifact.tarball,
                    '--access=public',
                    '--tag=latest',
                    '--registry=https://registry.npmjs.org',
                    '--provenance',
                    '--ignore-scripts',
                ],
                { stdin: 'ignore', stdout: 'ignore', stderr: 'ignore' },
            ).exited
            if (result !== 0)
                throw new Error(`npm publish failed for ${artifact.name}`)
        },
    })
}
