import type {
    NpmPackOutput,
    PackageIdentity,
    PackedArtifact,
    ReleaseEvent,
    ReleaseMetadata,
} from './Types/release.types.ts'
import type {
    WorkflowRun,
    WorkflowRunsPage,
} from './Types/workflow-runs.types.ts'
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

function isNullableString(value: unknown): value is string | null {
    return value === null || typeof value === 'string'
}

function isWorkflowRun(value: unknown): value is WorkflowRun {
    return (
        isRecord(value) &&
        positiveInteger(value.id) &&
        positiveInteger(value.run_attempt) &&
        typeof value.run_started_at === 'string' &&
        Number.isFinite(Date.parse(value.run_started_at)) &&
        typeof value.path === 'string' &&
        typeof value.event === 'string' &&
        typeof value.head_sha === 'string' &&
        isNullableString(value.head_branch) &&
        (value.head_repository === null ||
            (isRecord(value.head_repository) &&
                typeof value.head_repository.full_name === 'string')) &&
        isNullableString(value.status) &&
        isNullableString(value.conclusion)
    )
}

export function isWorkflowRunsPage(value: unknown): value is WorkflowRunsPage {
    return (
        isRecord(value) &&
        typeof value.total_count === 'number' &&
        Number.isSafeInteger(value.total_count) &&
        value.total_count >= 0 &&
        Array.isArray(value.workflow_runs) &&
        value.workflow_runs.every(isWorkflowRun)
    )
}
