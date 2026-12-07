export interface ReleaseMetadata {
    id: number
    tag_name: string
    draft: boolean
    prerelease: boolean
    published_at: string
}

export interface ReleaseEvent {
    release: ReleaseMetadata
}

export interface SelectedRelease {
    release: ReleaseMetadata
    tag: string
    version: string
    repository: string
}

export interface VerifiedSourceRelease extends SelectedRelease {
    commit: string
    manifest: PackageIdentity & Record<string, unknown>
}

export interface ReleaseCheckoutOperations {
    select: () => SelectedRelease
    packageName: () => string
    command: (program: string, args: readonly string[]) => string
}

export interface PackageIdentity {
    name: string
    version: string
}

export interface PackedArtifact {
    name: string
    version: string
    filename: string
    files: { path: string }[]
}

// `npm pack --json` prints an array up to npm 11 and an object keyed by
// package name from npm 12 on.
export type NpmPackOutput = PackedArtifact[] | Record<string, PackedArtifact>
