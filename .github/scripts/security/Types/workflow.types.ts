/** What a GitHub Actions workflow runs and with which privileges. */
export interface WorkflowSummary {
    /** Repository path, for example `.github/workflows/ci.yml`. */
    readonly path: string
    /**
     * Grants a write permission, uses a deployment environment or secrets
     * beyond the workflow token, or runs on `pull_request_target` or
     * `workflow_run`.
     */
    readonly privileged: boolean
    /** Remote actions and reusable workflows as `owner/repo`, lower case. */
    readonly actions: readonly string[]
    /** Same-repository reusable workflows it calls, as repository paths. */
    readonly calls: readonly string[]
}
