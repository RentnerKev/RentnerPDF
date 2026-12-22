export interface RequiredWorkflow {
    name: string
    file: string
}

export interface ReleaseCommit {
    repository: string
    commit: string
    tag: string
}

/** The fields of a GitHub Actions run that decide whether it counts. */
export interface WorkflowRun {
    id: number
    run_attempt: number
    /** Start of the latest attempt; a re-run resets it. */
    run_started_at: string
    path: string
    event: string
    head_sha: string
    head_branch: string | null
    /** `null` when the fork of the run was deleted. */
    head_repository: { full_name: string } | null
    status: string | null
    conclusion: string | null
}

export interface WorkflowRunsPage {
    total_count: number
    workflow_runs: WorkflowRun[]
}

export interface WorkflowState {
    workflow: RequiredWorkflow
    run: WorkflowRun | undefined
    verdict: 'passed' | 'running' | 'missing' | 'stopped'
}

export interface WorkflowGateOperations {
    /** Reads one page of the runs of the release commit, starting at 1. */
    page: (page: number) => WorkflowRunsPage
    pause: (milliseconds: number) => Promise<void>
    /** Milliseconds of a clock that never goes back. */
    now: () => number
    log: (message: string) => void
}
