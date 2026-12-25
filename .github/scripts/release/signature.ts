import { createHash } from 'node:crypto'
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { api, command, isMain, isRecord, requiredEnv } from '../lib/runtime.ts'
import { verifyReleaseArtifacts } from './artifacts.ts'
import { validRelease, verifyNpmRelease } from './identity.ts'
import { readPublicProvenance } from './registry.ts'
import { isReleaseMetadata } from './release-validation.ts'
import type { ReleaseArtifact } from './Types/registry.types.ts'
import type { VerifiedSourceRelease } from './Types/release.types.ts'

const filename = 'npm-provenance.intoto.jsonl'

async function verifiedBundle(
    packages: readonly ReleaseArtifact[],
    source: VerifiedSourceRelease,
): Promise<string> {
    const bundles = await Promise.all(
        packages.map(async (artifact) => {
            const bundle = await readPublicProvenance(artifact, source.commit)
            if (!bundle)
                throw new Error(
                    `Missing npm provenance for ${artifact.name}@${artifact.version}`,
                )
            return { artifact, line: JSON.stringify(bundle) }
        }),
    )
    const directory = mkdtempSync(join(tmpdir(), 'rentnerpdf-provenance-'))
    try {
        const lines = bundles.map(({ artifact, line }, index) => {
            const path = join(directory, `bundle-${index}.jsonl`)
            writeFileSync(path, `${line}\n`, { flag: 'wx' })
            try {
                command('gh', [
                    'attestation',
                    'verify',
                    artifact.tarball,
                    '--bundle',
                    path,
                    '--digest-alg',
                    'sha512',
                    '--repo',
                    source.repository,
                    '--signer-workflow',
                    `${source.repository}/.github/workflows/npm-publish.yml`,
                    '--source-ref',
                    `refs/tags/${source.tag}`,
                    '--source-digest',
                    source.commit,
                    '--deny-self-hosted-runners',
                ])
            } catch {
                throw new Error(
                    `npm signature verification failed for ${artifact.name}@${artifact.version}`,
                )
            }
            return line
        })
        return `${lines.join('\n')}\n`
    } finally {
        rmSync(directory, { recursive: true, force: true })
    }
}

export function signatureAssetExists(
    assets: readonly unknown[],
    digest: string,
): boolean {
    const named = assets.filter(
        (asset) => isRecord(asset) && asset.name === filename,
    )
    if (!named.length) return false
    const [asset] = named
    if (
        named.length !== 1 ||
        !isRecord(asset) ||
        asset.state !== 'uploaded' ||
        asset.digest !== digest
    )
        throw new Error(
            'GitHub Release already has a conflicting signature asset',
        )
    return true
}

async function uploadSignature(
    source: VerifiedSourceRelease,
    body: string,
): Promise<void> {
    // Address the upload by numeric release ID so a replacement at the same
    // tag cannot receive this signature.
    const endpoint = `repos/${source.repository}/releases/${source.release.id}`
    const release = api(
        endpoint,
        (
            value,
        ): value is VerifiedSourceRelease['release'] & { immutable: boolean } =>
            isReleaseMetadata(value) &&
            'immutable' in value &&
            typeof value.immutable === 'boolean',
    )
    if (release.id !== source.release.id || !validRelease(release, source.tag))
        throw new Error('GitHub release changed before signature upload')
    if (release.immutable) {
        console.log('GitHub already attests the immutable release')
        return
    }
    const digest = `sha256:${createHash('sha256').update(body).digest('hex')}`
    const pages: unknown = JSON.parse(
        command('gh', [
            'api',
            '--paginate',
            '--slurp',
            `${endpoint}/assets?per_page=100`,
        ]),
    )
    if (!Array.isArray(pages) || !pages.every(Array.isArray))
        throw new Error('Invalid GitHub Release assets response')
    if (signatureAssetExists(pages.flat(), digest)) {
        console.log('Verified the existing GitHub Release signature asset')
        return
    }

    const result = await fetch(
        `https://uploads.github.com/${endpoint}/assets?name=${filename}`,
        {
            method: 'POST',
            headers: {
                Authorization: `Bearer ${requiredEnv('GH_TOKEN')}`,
                Accept: 'application/vnd.github+json',
                'Content-Type': 'application/jsonl',
            },
            body,
            redirect: 'error',
            signal: AbortSignal.timeout(30_000),
        },
    )
    if (result.status !== 201)
        throw new Error(
            `GitHub Release signature upload failed (HTTP ${result.status})`,
        )
    if (!signatureAssetExists([await result.json()], digest))
        throw new Error('GitHub did not return the uploaded signature asset')
    console.log(`Uploaded ${filename} for ${source.tag}`)
}

if (isMain(import.meta.url)) {
    const eventCommit = requiredEnv('GITHUB_SHA')
    const source = verifyNpmRelease(eventCommit)
    const packages = verifyReleaseArtifacts(
        resolve('packages'),
        source.commit,
        source.manifest,
    )
    const bundle = await verifiedBundle(packages, source)
    const fresh = verifyNpmRelease(eventCommit)
    if (
        fresh.release.id !== source.release.id ||
        fresh.commit !== source.commit ||
        fresh.tag !== source.tag
    )
        throw new Error('GitHub release changed before signature upload')
    await uploadSignature(fresh, bundle)
}
