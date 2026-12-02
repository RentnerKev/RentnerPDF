import { resolve } from 'node:path'
import { command, isMain, requiredEnv } from '../lib/runtime.ts'
import { verifyReleaseArtifacts } from './artifacts.ts'
import { npmReleaseMode, verifyNpmRelease } from './identity.ts'
import {
    assertArtifactIdentity,
    assertChannelProgression,
    lookupPackage,
    lookupChannels,
    verifyPublication,
} from './registry.ts'
import { stagePackage } from './stage.ts'
import { verifyTrustedPublisher } from './trusted-publisher.ts'

if (isMain(import.meta.url)) {
    const eventCommit = requiredEnv('GITHUB_SHA')
    const source = verifyNpmRelease(eventCommit)
    const mode = npmReleaseMode(source.version)
    if (process.argv[2] !== mode)
        throw new Error(
            'npm publication job does not match the release version',
        )
    if (mode === 'stage') requiredEnv('NODE_AUTH_TOKEN')
    else if (process.env.NODE_AUTH_TOKEN || process.env.NPM_TOKEN)
        throw new Error(
            'Trusted publishing requires a token-free npm environment',
        )
    const artifacts = verifyReleaseArtifacts(
        resolve('packages'),
        source.commit,
        source.manifest,
    )
    const checkChannel = (latest: string | undefined, version: string) => {
        // npm creates this placeholder on the first stage of a new package.
        if (!(mode === 'stage' && latest === '0.0.0-stage'))
            assertChannelProgression(latest, version)
    }

    // Check the whole suite before the first write, including a partial rerun.
    const packages = await Promise.all(
        artifacts.map(async (artifact) => {
            const [existing, { latest }] = await Promise.all([
                lookupPackage(artifact.name, artifact.version),
                lookupChannels(artifact.name),
            ])
            if (existing) assertArtifactIdentity(existing, artifact)
            checkChannel(latest, artifact.version)
            return { artifact, existing }
        }),
    )
    if (mode === 'oidc') {
        const request = {
            requestUrl: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_URL'),
            requestToken: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_TOKEN'),
        }
        await Promise.all(
            artifacts.map(({ name }) => verifyTrustedPublisher(name, request)),
        )
    }

    const supportingPackages = packages.slice(0, -1)
    const stageDependencies =
        mode === 'stage' && supportingPackages.some(({ existing }) => !existing)
    const wave = stageDependencies ? supportingPackages : packages
    /* eslint-disable no-await-in-loop -- Dependencies must be visible before the main package can be staged or published. */
    for (const { artifact, existing } of wave) {
        if (existing) {
            await verifyPublication(artifact)
            console.log(`Verified ${artifact.name}@${artifact.version} on npm`)
            continue
        }
        const fresh = verifyNpmRelease(eventCommit)
        if (
            fresh.commit !== source.commit ||
            fresh.release.id !== source.release.id
        )
            throw new Error('GitHub release changed before publication')
        checkChannel(
            (await lookupChannels(artifact.name)).latest,
            artifact.version,
        )
        if (mode === 'stage') await stagePackage(artifact)
        else {
            command('npm', [
                'publish',
                artifact.tarball,
                '--access=public',
                '--tag=latest',
                '--registry=https://registry.npmjs.org',
                '--provenance',
                '--ignore-scripts',
            ])
            await verifyPublication(artifact)
            console.log(
                `Published and verified ${artifact.name}@${artifact.version} on npm`,
            )
        }
    }
    /* eslint-enable no-await-in-loop */
    if (stageDependencies)
        console.log(
            'Approve the seven supporting packages on npm, then rerun this job to stage the main package.',
        )
}
