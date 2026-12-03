import type { BotCommit, Provenance } from './Types/dependabot.types.ts'

export function verifiedDependabotCommits(commits: BotCommit[]): boolean {
    return (
        commits.length > 0 &&
        commits.length < 100 &&
        commits.every(
            (commit) =>
                commit.author?.login === 'dependabot[bot]' &&
                commit.commit.verification.verified,
        )
    )
}

export function eligibleDependabot(provenance: Provenance): boolean {
    const { run, pr, repository, runId, attempt, head, prNumber, workflowId } =
        provenance
    if (
        !Number.isSafeInteger(runId) ||
        runId <= 0 ||
        !Number.isSafeInteger(attempt) ||
        attempt <= 0 ||
        !Number.isSafeInteger(prNumber) ||
        prNumber <= 0 ||
        !/^[a-f0-9]{40}$/.test(head)
    )
        return false
    if (
        run.id !== runId ||
        run.run_attempt !== attempt ||
        run.workflow_id !== workflowId ||
        run.name !== 'Dependabot Metadata' ||
        run.path !== '.github/workflows/dependabot-metadata.yml' ||
        run.status !== 'completed' ||
        run.conclusion !== 'success' ||
        run.event !== 'pull_request' ||
        run.actor.login !== 'dependabot[bot]' ||
        run.triggering_actor.login !== 'dependabot[bot]' ||
        run.head_repository.full_name !== repository ||
        run.head_sha !== head ||
        !run.head_branch.startsWith('dependabot/') ||
        run.pull_requests.length !== 1 ||
        run.pull_requests[0]?.number !== prNumber
    )
        return false
    if (
        pr.number !== prNumber ||
        pr.user.login !== 'dependabot[bot]' ||
        pr.state !== 'open' ||
        pr.draft ||
        pr.base.ref !== 'main' ||
        pr.head.sha !== head ||
        pr.head.repo.full_name !== repository ||
        !pr.head.ref.startsWith('dependabot/')
    )
        return false
    if (
        !provenance.baseWorkflow ||
        provenance.sourceWorkflow !== provenance.baseWorkflow
    )
        return false
    if (
        provenance.totalArtifacts >= 100 ||
        provenance.totalArtifacts !== provenance.artifacts.length
    )
        return false
    const prefix = `dependabot-auto-merge-${prNumber}-${head}-${attempt}-`
    const markers = provenance.artifacts.filter(
        (artifact) =>
            !artifact.expired &&
            (artifact.name === `${prefix}patch` ||
                artifact.name === `${prefix}minor`),
    )
    const [marker] = markers
    if (
        markers.length !== 1 ||
        !marker ||
        marker.workflow_run.id !== runId ||
        marker.workflow_run.head_sha !== head ||
        !/^sha256:[a-f0-9]{64}$/.test(marker.digest)
    )
        return false
    return verifiedDependabotCommits(provenance.commits)
}
