import type { Provenance } from '../../../scripts/security/Types/dependabot.types.ts'

const head = 'a'.repeat(40)
type ProvenanceFixture = Provenance & {
    artifacts: [Provenance['artifacts'][number]]
    commits: [Provenance['commits'][number]]
}

/** A Dependabot pull request whose metadata run every check accepts. */
export function provenance(): ProvenanceFixture {
    return {
        repository: 'RentnerKev/RentnerPDF',
        runId: 42,
        attempt: 2,
        head,
        prNumber: 7,
        workflowId: 9,
        run: {
            id: 42,
            run_attempt: 2,
            workflow_id: 9,
            name: 'Dependabot Metadata',
            path: '.github/workflows/dependabot-metadata.yml',
            event: 'pull_request',
            status: 'completed',
            conclusion: 'success',
            head_sha: head,
            head_branch: 'dependabot/bun/react',
            actor: { login: 'dependabot[bot]' },
            triggering_actor: { login: 'dependabot[bot]' },
            head_repository: { full_name: 'RentnerKev/RentnerPDF' },
            pull_requests: [{ number: 7 }],
        },
        pr: {
            number: 7,
            state: 'open',
            draft: false,
            user: { login: 'dependabot[bot]' },
            base: { ref: 'main', sha: 'b'.repeat(40) },
            head: {
                sha: head,
                ref: 'dependabot/bun/react',
                repo: { full_name: 'RentnerKev/RentnerPDF' },
            },
        },
        artifacts: [
            {
                name: `dependabot-auto-merge-7-${head}-2-patch`,
                expired: false,
                digest: `sha256:${'c'.repeat(64)}`,
                workflow_run: { id: 42, head_sha: head },
            },
        ],
        totalArtifacts: 1,
        commits: [
            {
                author: { login: 'dependabot[bot]' },
                commit: { verification: { verified: true } },
            },
        ],
        sourceWorkflow: 'trusted metadata definition',
        baseWorkflow: 'trusted metadata definition',
    }
}
