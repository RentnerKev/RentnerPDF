import { expect, test } from 'bun:test'
import {
    isArtifactsResponse,
    isBotCommits,
    isMetadataRun,
    isPullRequest,
    isWorkflowContents,
    isWorkflowDefinition,
    isWorkflowRunEvent,
} from '../../scripts/security/dependabot-validation.ts'

const run = {
    id: 42,
    run_attempt: 2,
    workflow_id: 9,
    name: 'Dependabot Metadata',
    path: '.github/workflows/dependabot-metadata.yml',
    event: 'pull_request',
    status: 'completed',
    conclusion: 'success',
    head_sha: 'a'.repeat(40),
    head_branch: 'dependabot/bun/react',
    actor: { login: 'dependabot[bot]' },
    triggering_actor: { login: 'dependabot[bot]' },
    head_repository: { full_name: 'RentnerKev/RentnerPDF' },
    pull_requests: [{ number: 7 }],
}

test('checks run, rerun and current PR shapes before evaluating provenance', () => {
    expect(isMetadataRun(run)).toBe(true)
    expect(isMetadataRun({ ...run, conclusion: null })).toBe(true)
    expect(isWorkflowRunEvent({ workflow_run: run })).toBe(true)
    for (const value of [
        null,
        {},
        { ...run, id: -1 },
        { ...run, actor: null },
        { ...run, pull_requests: [{ number: '7' }] },
    ])
        expect(isMetadataRun(value)).toBe(false)
    expect(isWorkflowRunEvent({ workflow_run: {} })).toBe(false)
    const pr = {
        number: 7,
        state: 'open',
        draft: false,
        user: { login: 'dependabot[bot]' },
        base: { ref: 'main', sha: 'b'.repeat(40) },
        head: {
            ref: run.head_branch,
            sha: run.head_sha,
            repo: run.head_repository,
        },
    }
    expect(isPullRequest(pr)).toBe(true)
    expect(isPullRequest({ ...pr, head: null })).toBe(false)
    expect(isPullRequest({ ...pr, number: '7' })).toBe(false)
})

test('checks artifact and commit shapes before authorizing a bot review', () => {
    const artifacts = {
        total_count: 1,
        artifacts: [
            {
                name: 'eligibility',
                expired: false,
                digest: `sha256:${'c'.repeat(64)}`,
                workflow_run: { id: 42, head_sha: run.head_sha },
            },
        ],
    }
    expect(isArtifactsResponse(artifacts)).toBe(true)
    expect(isArtifactsResponse({ total_count: 0, artifacts: [] })).toBe(true)
    expect(isArtifactsResponse({ ...artifacts, total_count: -1 })).toBe(false)
    expect(
        isArtifactsResponse({
            ...artifacts,
            artifacts: [{ ...artifacts.artifacts[0], workflow_run: null }],
        }),
    ).toBe(false)
    const commit = {
        author: { login: 'dependabot[bot]' },
        commit: { verification: { verified: true } },
    }
    expect(isBotCommits([commit])).toBe(true)
    expect(isBotCommits([{ ...commit, author: null }])).toBe(true)
    expect(
        isBotCommits([
            { ...commit, commit: { verification: { verified: 'true' } } },
        ]),
    ).toBe(false)
    expect(isBotCommits({})).toBe(false)
    expect(isWorkflowDefinition({ id: 9, path: run.path })).toBe(true)
    expect(isWorkflowDefinition({ id: 0, path: run.path })).toBe(false)
    expect(isWorkflowContents({ content: 'verified base64 data' })).toBe(true)
    expect(isWorkflowContents({ content: null })).toBe(false)
})
