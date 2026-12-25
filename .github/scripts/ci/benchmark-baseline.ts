import { readFileSync } from 'node:fs'
import { isMain } from '../lib/runtime.ts'
import { stableVersion, validRelease } from '../release/identity.ts'
import {
    isPackageIdentity,
    isReleaseMetadata,
} from '../release/release-validation.ts'

const stableTag = /^v(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)\.(?:0|[1-9]\d*)$/

/** Select the highest published stable tag below the candidate version. */
export function previousStableTag(candidate: string, pages: unknown): string {
    stableVersion(`v${candidate}`)
    if (!Array.isArray(pages)) throw new Error('Expected paginated releases')
    let previous: string | undefined
    for (const page of pages as unknown[]) {
        if (!Array.isArray(page)) throw new Error('Expected a release page')
        for (const release of page as unknown[]) {
            if (!isReleaseMetadata(release)) continue
            const tag = release.tag_name
            if (!stableTag.test(tag) || !validRelease(release, tag)) continue
            const version = tag.slice(1)
            if (
                Bun.semver.order(version, candidate) < 0 &&
                (previous === undefined ||
                    Bun.semver.order(version, previous.slice(1)) > 0)
            ) {
                previous = tag
            }
        }
    }
    if (previous === undefined)
        throw new Error(`No published stable release precedes v${candidate}`)
    return previous
}

if (isMain(import.meta.url)) {
    const [manifestFile, releasesFile] = Bun.argv.slice(2)
    if (manifestFile === undefined || releasesFile === undefined)
        throw new Error('Expected the candidate manifest and release pages')
    const manifest: unknown = JSON.parse(readFileSync(manifestFile, 'utf8'))
    if (!isPackageIdentity(manifest))
        throw new Error('Invalid candidate manifest')
    const pages: unknown = JSON.parse(readFileSync(releasesFile, 'utf8'))
    process.stdout.write(`${previousStableTag(manifest.version, pages)}\n`)
}
