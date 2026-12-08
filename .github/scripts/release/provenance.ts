import { isRecord } from '../lib/runtime.ts'
import type { ExpectedArtifact } from './Types/registry.types.ts'

const slsaV1 = 'https://slsa.dev/provenance/v1'
const repository = 'https://github.com/RentnerKev/RentnerPDF'

// Select npm-hosted SLSA provenance for the tested package and release.
// Callers must verify the bundle's signature independently.
export function releaseProvenanceBundle(
    document: unknown,
    artifact: ExpectedArtifact,
    commit: string,
): Record<string, unknown> | undefined {
    if (!isRecord(document) || !Array.isArray(document.attestations))
        throw new Error('Invalid npm attestations response')
    const statements = document.attestations.filter(
        (attestation: unknown) =>
            isRecord(attestation) && attestation.predicateType === slsaV1,
    )
    if (!statements.length) return undefined
    const [attestation] = statements
    const bundle =
        isRecord(attestation) && isRecord(attestation.bundle)
            ? attestation.bundle
            : undefined
    const envelope = bundle?.dsseEnvelope
    if (
        statements.length !== 1 ||
        !isRecord(envelope) ||
        envelope.payloadType !== 'application/vnd.in-toto+json' ||
        typeof envelope.payload !== 'string'
    )
        throw new Error('Invalid npm provenance envelope')
    const payload = Buffer.from(envelope.payload, 'base64')
    if (payload.toString('base64') !== envelope.payload)
        throw new Error('Invalid npm provenance payload')
    const statement: unknown = JSON.parse(payload.toString('utf8'))
    if (
        !isRecord(statement) ||
        // oxlint-disable-next-line no-underscore-dangle -- in-toto calls this field "_type"
        statement._type !== 'https://in-toto.io/Statement/v1' ||
        statement.predicateType !== slsaV1 ||
        !Array.isArray(statement.subject) ||
        !isRecord(statement.predicate) ||
        !isRecord(statement.predicate.buildDefinition)
    )
        throw new Error('Invalid npm provenance statement')
    const [subject] = statement.subject
    const build = statement.predicate.buildDefinition
    const workflow = isRecord(build.externalParameters)
        ? build.externalParameters.workflow
        : undefined
    const ref = `refs/tags/v${artifact.version}`
    const subjectMatches =
        statement.subject.length === 1 &&
        isRecord(subject) &&
        subject.name ===
            `pkg:npm/%40${artifact.name.slice(1)}@${artifact.version}` &&
        isRecord(subject.digest) &&
        typeof subject.digest.sha512 === 'string' &&
        /^[a-f0-9]{128}$/.test(subject.digest.sha512) &&
        `sha512-${Buffer.from(subject.digest.sha512, 'hex').toString('base64')}` ===
            artifact.integrity
    const workflowMatches =
        isRecord(workflow) &&
        workflow.repository === repository &&
        workflow.path === '.github/workflows/npm-publish.yml' &&
        workflow.ref === ref
    const source = Array.isArray(build.resolvedDependencies)
        ? build.resolvedDependencies.filter(
              (dependency: unknown) =>
                  isRecord(dependency) &&
                  dependency.uri === `git+${repository}@${ref}`,
          )
        : []
    const [dependency] = source
    const commitMatches =
        /^[a-f0-9]{40}$/.test(commit) &&
        source.length === 1 &&
        isRecord(dependency) &&
        isRecord(dependency.digest) &&
        dependency.digest.gitCommit === commit
    if (!subjectMatches || !workflowMatches || !commitMatches)
        throw new Error(
            `npm provenance differs from the verified release of ${artifact.name}@${artifact.version}`,
        )
    return bundle
}
