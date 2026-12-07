import type {
    NpmPackOutput,
    PackageIdentity,
    PackedArtifact,
    ReleaseEvent,
    ReleaseMetadata,
} from './Types/release.types.ts'
import { isRecord, positiveInteger } from '../lib/runtime.ts'

export function isReleaseMetadata(value: unknown): value is ReleaseMetadata {
    return (
        isRecord(value) &&
        positiveInteger(value.id) &&
        typeof value.tag_name === 'string' &&
        typeof value.draft === 'boolean' &&
        typeof value.prerelease === 'boolean' &&
        typeof value.published_at === 'string'
    )
}

export function isReleaseEvent(value: unknown): value is ReleaseEvent {
    return isRecord(value) && isReleaseMetadata(value.release)
}

export function isPackageIdentity(value: unknown): value is PackageIdentity {
    return (
        isRecord(value) &&
        typeof value.name === 'string' &&
        typeof value.version === 'string'
    )
}

function isPackedArtifact(value: unknown): value is PackedArtifact {
    return (
        isRecord(value) &&
        typeof value.name === 'string' &&
        typeof value.version === 'string' &&
        typeof value.filename === 'string' &&
        Array.isArray(value.files) &&
        value.files.every(
            (file: unknown) => isRecord(file) && typeof file.path === 'string',
        )
    )
}

export function isNpmPackOutput(value: unknown): value is NpmPackOutput {
    const artifacts: unknown = isRecord(value) ? Object.values(value) : value
    return Array.isArray(artifacts) && artifacts.every(isPackedArtifact)
}
