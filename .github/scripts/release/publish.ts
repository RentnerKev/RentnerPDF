import { resolve } from 'node:path'
import { command, isMain, requiredEnv } from '../lib/runtime.ts'
import { verifyReleaseArtifacts } from './artifacts.ts'
import { npmReleaseMode, verifyNpmRelease } from './identity.ts'
import {
    assertArtifactIdentity,
    assertChannelProgression,
    lookupPackage,
    lookupChannels,
    publishAndVerify,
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
    const [artifact] = verifyReleaseArtifacts(
        resolve('packages'),
        source.commit,
        source.manifest,
    )
    if (!artifact) throw new Error('Missing verified npm tarball')
    const { name, version } = artifact
    const checkChannel = (latest: string | undefined) => {
        // npm creates this placeholder on the first stage of a new package.
        if (!(mode === 'stage' && latest === '0.0.0-stage'))
            assertChannelProgression(latest, version)
    }

    const [existing, { latest }] = await Promise.all([
        lookupPackage(name, version),
        lookupChannels(name),
    ])
    if (existing) assertArtifactIdentity(existing, artifact)
    checkChannel(latest)
    if (mode === 'oidc') {
        const request = {
            requestUrl: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_URL'),
            requestToken: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_TOKEN'),
        }
        await verifyTrustedPublisher(name, request)
    }

    if (existing) {
        await verifyPublication(artifact)
        console.log(`Verified ${name}@${version} on npm`)
    } else {
        const fresh = verifyNpmRelease(eventCommit)
        if (
            fresh.commit !== source.commit ||
            fresh.release.id !== source.release.id
        )
            throw new Error('GitHub release changed before publication')
        checkChannel((await lookupChannels(name)).latest)
        if (mode === 'stage') await stagePackage(artifact)
        else {
            await publishAndVerify(artifact, () =>
                command('npm', [
                    'publish',
                    artifact.tarball,
                    '--access=public',
                    '--tag=latest',
                    '--registry=https://registry.npmjs.org',
                    '--provenance',
                    '--ignore-scripts',
                ]),
            )
            console.log(`Published and verified ${name}@${version} on npm`)
        }
    }
}
