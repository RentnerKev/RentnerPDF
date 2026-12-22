import type {
    ReleaseCommit,
    RequiredWorkflow,
    WorkflowGateOperations,
    WorkflowRun,
    WorkflowState,
} from './Types/workflow-runs.types.ts'
import { repositoryPolicy } from '../lib/repository.ts'
import { api, eventData, isMain, requiredEnv } from '../lib/runtime.ts'
import { stableVersion } from './identity.ts'
import { isReleaseEvent, isWorkflowRunsPage } from './releaseValidation.ts'

// The npm release publishes only a commit that passed these workflows.
export const requiredWorkflows: readonly RequiredWorkflow[] = [
    { name: 'CI', file: 'ci.yml' },
    { name: 'Rendering', file: 'rendering.yml' },
    { name: 'Standards', file: 'standards.yml' },
]

// The slowest successful CI run on main took 31 minutes.
export const workflowWaitMilliseconds = 45 * 60_000
export const workflowPollMilliseconds = 30_000
// GitHub can list a run shortly after the push or the manual start.
export const missingRunGraceMilliseconds = 2 * 60_000
export const maximumReadFailures = 5

export const runsPerPage = 100
// GitHub returns at most 1,000 runs for a filtered list.
const maximumPages = 10

function readRuns(page: WorkflowGateOperations['page']): WorkflowRun[] {
    const runs: WorkflowRun[] = []
    for (let number = 1; number <= maximumPages; number++) {
        const { total_count: total, workflow_runs: next } = page(number)
        runs.push(...next)
        if (runs.length >= total) return runs
        if (next.length === 0) break
    }
    throw new Error('GitHub returned an incomplete list of workflow runs')
}

/**
 * Whether the run tested the release commit with this repository's own code:
 * a push to `main` or a manual start on `main` or on the release tag. A pull
 * request run tests a merge commit instead of its head commit.
 */
function countsForRelease(
    run: WorkflowRun,
    workflow: RequiredWorkflow,
    release: ReleaseCommit,
): boolean {
    const manual = run.event === 'workflow_dispatch'
    return (
        run.path === `.github/workflows/${workflow.file}` &&
        run.head_sha === release.commit &&
        run.head_repository?.full_name === release.repository &&
        ((run.head_branch === 'main' && (manual || run.event === 'push')) ||
            (run.head_branch === release.tag && manual))
    )
}

function startedLater(run: WorkflowRun, other: WorkflowRun): boolean {
    const difference =
        Date.parse(run.run_started_at) - Date.parse(other.run_started_at)
    return difference === 0 ? run.id > other.id : difference > 0
}

function runVerdict(run: WorkflowRun): WorkflowState['verdict'] {
    if (run.status === 'action_required') return 'stopped'
    // A finished run can appear without its conclusion for a moment.
    if (run.status !== 'completed' || run.conclusion === null) return 'running'
    return run.conclusion === 'success' ? 'passed' : 'stopped'
}

/** The state of each required workflow; only its latest attempt counts. */
export function workflowStates(
    runs: readonly WorkflowRun[],
    release: ReleaseCommit,
): WorkflowState[] {
    return requiredWorkflows.map((workflow) => {
        const run = runs
            .filter((candidate) =>
                countsForRelease(candidate, workflow, release),
            )
            .reduce<WorkflowRun | undefined>(
                (latest, candidate) =>
                    latest && !startedLater(candidate, latest)
                        ? latest
                        : candidate,
                undefined,
            )
        return { workflow, run, verdict: run ? runVerdict(run) : 'missing' }
    })
}

function describeState(
    { workflow, run }: WorkflowState,
    { repository }: ReleaseCommit,
): string {
    if (!run) return `${workflow.name}: no run`
    const state =
        (run.status === 'completed' ? run.conclusion : run.status) ?? 'unknown'
    return `${workflow.name}: ${state.replaceAll('_', ' ')}, attempt ${run.run_attempt}, https://github.com/${repository}/actions/runs/${run.id}`
}

function gateFailure(
    reason: string,
    states: readonly WorkflowState[],
    release: ReleaseCommit,
): Error {
    const open = states.filter(({ verdict }) => verdict !== 'passed')
    const restart = open.filter(({ verdict }) => verdict !== 'running')
    const lines = [
        `${reason} for the release commit ${release.commit}:`,
        ...open.map((state) => `- ${describeState(state, release)}`),
    ]
    if (restart.length > 0)
        lines.push(
            'Start a new run on the release tag, which also works when main has moved on:',
            ...restart.map(
                ({ workflow }) =>
                    `  gh workflow run ${workflow.file} --repo ${release.repository} --ref ${release.tag}`,
            ),
        )
    lines.push(
        'When every workflow has passed, re-run the failed jobs of this release run.',
    )
    return new Error(lines.join('\n'))
}

/**
 * Returns when the latest run of every required workflow succeeded for the
 * release commit. Waits for running workflows within the time limit and
 * throws when one failed, was cancelled or has no run.
 */
export async function requireSuccessfulWorkflows(
    release: ReleaseCommit,
    operations: WorkflowGateOperations,
): Promise<void> {
    let failures = 0
    let progress = ''
    /* eslint-disable no-await-in-loop -- Each poll depends on the preceding answer. */
    for (let waited = 0; ; waited += workflowPollMilliseconds) {
        const expired = waited >= workflowWaitMilliseconds
        let runs: WorkflowRun[] | undefined
        try {
            runs = readRuns(operations.page)
            failures = 0
        } catch (error) {
            failures++
            if (expired || failures >= maximumReadFailures)
                throw new Error(
                    `The workflow runs of the release commit ${release.commit} could not be read. Re-run the failed jobs of this release run.`,
                    { cause: error },
                )
        }
        if (runs) {
            const states = workflowStates(runs, release)
            if (states.every(({ verdict }) => verdict === 'passed')) {
                for (const state of states)
                    operations.log(describeState(state, release))
                return
            }
            if (
                states.some(
                    ({ verdict }) =>
                        verdict === 'stopped' ||
                        (verdict === 'missing' &&
                            waited >= missingRunGraceMilliseconds),
                )
            )
                throw gateFailure(
                    'A required workflow did not pass',
                    states,
                    release,
                )
            if (expired)
                throw gateFailure(
                    `A required workflow did not finish within ${workflowWaitMilliseconds / 60_000} minutes`,
                    states,
                    release,
                )
            const current = states
                .filter(({ verdict }) => verdict !== 'passed')
                .map((state) => describeState(state, release))
                .join('\n')
            if (current !== progress) operations.log(`Waiting for\n${current}`)
            progress = current
        }
        await operations.pause(workflowPollMilliseconds)
    }
    /* eslint-enable no-await-in-loop */
}

if (isMain(import.meta.url)) {
    const { repository } = repositoryPolicy()
    const tag = eventData(isReleaseEvent).release.tag_name
    stableVersion(tag)
    const commit = requiredEnv('GITHUB_SHA')
    if (!/^[a-f0-9]{40}$/.test(commit)) throw new Error('Invalid GITHUB_SHA')
    await requireSuccessfulWorkflows(
        { repository, commit, tag },
        {
            page: (page) =>
                api(
                    `repos/${repository}/actions/runs?head_sha=${commit}&per_page=${runsPerPage}&page=${page}`,
                    isWorkflowRunsPage,
                ),
            pause: (milliseconds) => Bun.sleep(milliseconds),
            log: (message) => console.log(message),
        },
    )
}
