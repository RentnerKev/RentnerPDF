import { resolve } from 'node:path'
import { command, isMain, requiredEnv } from '../lib/runtime.ts'
import { verifyReleaseArtifacts } from './artifacts.ts'
import { verifyNpmRelease } from './identity.ts'
import {
    assertArtifactIdentity,
    assertChannelProgression,
    lookupPackage,
    lookupChannels,
    publishAndVerify,
    verifyPublication,
} from './registry.ts'
import { verifyTrustedPublisher } from './trusted-publisher.ts'

if (isMain(import.meta.url)) {
    const eventCommit = requiredEnv('GITHUB_SHA')
    const source = verifyNpmRelease(eventCommit)
    if (process.env.NODE_AUTH_TOKEN || process.env.NPM_TOKEN)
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
    const [existing, { latest }] = await Promise.all([
        lookupPackage(name, version),
        lookupChannels(name),
    ])
    if (existing) assertArtifactIdentity(existing, artifact)
    assertChannelProgression(latest, version)
    await verifyTrustedPublisher(name, {
        requestUrl: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_URL'),
        requestToken: requiredEnv('ACTIONS_ID_TOKEN_REQUEST_TOKEN'),
    })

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
        assertChannelProgression((await lookupChannels(name)).latest, version)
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
