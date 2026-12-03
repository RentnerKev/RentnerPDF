import type {
    ReleaseCheckoutOperations,
    SelectedRelease,
    VerifiedSourceRelease,
} from './Types/release.types.ts'
import { repositoryPolicy } from '../lib/repository.ts'
import {
    isPackageIdentity,
    isReleaseEvent,
    isReleaseMetadata,
} from './releaseValidation.ts'
import {
    containsControlCharacters,
    api,
    command,
    eventData,
    isMain,
    parseJson,
    requiredEnv,
} from '../lib/runtime.ts'
import type { ReleaseMetadata } from './Types/release.types.ts'

export function stableVersion(tag: string): string {
    if (
        containsControlCharacters(tag) ||
        !/^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(tag)
    )
        throw new Error('Expected a stable vMAJOR.MINOR.PATCH tag')
    return tag.slice(1)
}

export function validRelease(release: ReleaseMetadata, tag: string): boolean {
    return (
        Number.isSafeInteger(release.id) &&
        release.id > 0 &&
        release.tag_name === tag &&
        release.draft === false &&
        release.prerelease === false &&
        typeof release.published_at === 'string' &&
        Number.isFinite(Date.parse(release.published_at))
    )
}

function selectedRelease(): SelectedRelease {
    const { repository } = repositoryPolicy()
    const event = eventData(isReleaseEvent)
    const tag = event.release.tag_name
    const version = stableVersion(tag)
    const release = api(
        `repos/${repository}/releases/tags/${tag}`,
        isReleaseMetadata,
    )
    if (!validRelease(release, tag) || release.id !== event.release.id)
        throw new Error('Release identity/channel mismatch')
    return { release, tag, version, repository }
}

const checkoutOperations: ReleaseCheckoutOperations = {
    select: selectedRelease,
    packageName: () => repositoryPolicy().packageName,
    command,
}

function verifySourceCheckout(
    operations: ReleaseCheckoutOperations,
): VerifiedSourceRelease {
    const selected = operations.select()
    if (
        stableVersion(selected.tag) !== selected.version ||
        !validRelease(selected.release, selected.tag)
    )
        throw new Error('Release identity/channel mismatch')
    const commit = operations.command('git', [
        'rev-parse',
        '--verify',
        `refs/tags/${selected.tag}^{commit}`,
    ])
    if (
        !/^[a-f0-9]{40}$/.test(commit) ||
        operations.command('git', ['rev-parse', 'HEAD']) !== commit
    )
        throw new Error('Tag checkout mismatch')
    const manifest = parseJson(
        operations.command('git', ['show', `${commit}:package.json`]),
        isPackageIdentity,
    )
    if (manifest.name !== operations.packageName())
        throw new Error('Committed package identity mismatch')
    operations.command('git', [
        'fetch',
        '--no-tags',
        'origin',
        'main:refs/remotes/origin/main',
    ])
    operations.command('git', [
        'merge-base',
        '--is-ancestor',
        commit,
        'refs/remotes/origin/main',
    ])
    const remote = operations
        .command('git', [
            'ls-remote',
            'origin',
            `refs/tags/${selected.tag}`,
            `refs/tags/${selected.tag}^{}`,
        ])
        .split('\n')
        .map((line) => line.split(/\s+/))
    const resolved =
        remote.find(([, ref]) => ref?.endsWith('^{}'))?.[0] ??
        remote.find(([, ref]) => ref === `refs/tags/${selected.tag}`)?.[0]
    if (resolved !== commit) throw new Error('Published tag moved')
    return { ...selected, commit, manifest: { ...manifest } }
}

export function verifyNpmRelease(
    eventCommit: string,
    operations: ReleaseCheckoutOperations = checkoutOperations,
): VerifiedSourceRelease {
    const source = verifySourceCheckout(operations)
    if (source.commit !== eventCommit)
        throw new Error('Release event does not match the tagged commit')
    if (
        source.manifest.version !== source.version ||
        source.manifest.private !== true
    )
        throw new Error(
            'Tag must match the committed private source manifest version',
        )
    if (source.version.startsWith('0.'))
        throw new Error('npm Trusted Publishing requires v1.0.0 or later')
    return source
}

if (isMain(import.meta.url)) verifyNpmRelease(requiredEnv('GITHUB_SHA'))
