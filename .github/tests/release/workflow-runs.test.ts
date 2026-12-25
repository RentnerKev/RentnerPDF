import { describe, expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'
import { isRecord } from '../../scripts/lib/runtime.ts'
import { isWorkflowRunsPage } from '../../scripts/release/release-validation.ts'
import {
    maximumReadFailures,
    missingRunGraceMilliseconds,
    recheckWaitMilliseconds,
    requiredWorkflows,
    requireSuccessfulWorkflows,
    runsPerPage,
    workflowPollMilliseconds,
    workflowWaitMilliseconds,
} from '../../scripts/release/workflow-runs.ts'
import type {
    ReleaseCommit,
    WorkflowRun,
    WorkflowRunsPage,
} from '../../scripts/release/Types/workflow-runs.types.ts'

const release: ReleaseCommit = {
    repository: 'RentnerKev/RentnerPDF',
    commit: 'd4e9c7dc4f1c3ddf529951e4bb896a75d4d546cf',
    tag: 'v1.3.2',
}

// The runs of v1.3.2 as GitHub returned them, reduced to the checked fields.
function recorded(
    id: number,
    file: string,
    overrides: Partial<WorkflowRun> = {},
): WorkflowRun {
    return {
        id,
        run_attempt: 1,
        run_started_at: '2026-12-21T22:08:54Z',
        path: `.github/workflows/${file}`,
        event: 'push',
        head_sha: release.commit,
        head_branch: 'main',
        head_repository: { full_name: release.repository },
        status: 'completed',
        conclusion: 'success',
        ...overrides,
    }
}

function ci(overrides?: Partial<WorkflowRun>) {
    return recorded(50910971784, 'ci.yml', overrides)
}
function rendering(overrides?: Partial<WorkflowRun>) {
    return recorded(50910972009, 'rendering.yml', overrides)
}
function standards(overrides?: Partial<WorkflowRun>) {
    return recorded(50910971964, 'standards.yml', overrides)
}
const others = [
    recorded(50911954150, 'npm-publish.yml', {
        event: 'release',
        head_branch: 'v1.3.2',
        run_started_at: '2026-12-21T22:14:08Z',
        status: 'in_progress',
        conclusion: null,
    }),
    recorded(50910971986, 'platforms.yml', { conclusion: 'failure' }),
]

const later = '2026-12-21T23:00:00Z'
const running = { status: 'in_progress', conclusion: null }
function link(id: number) {
    return `https://github.com/RentnerKev/RentnerPDF/actions/runs/${id}`
}
function start(file: string) {
    return `gh workflow run ${file} --repo RentnerKev/RentnerPDF --ref v1.3.2`
}

function answer(runs: WorkflowRun[]): WorkflowRunsPage {
    return { total_count: runs.length, workflow_runs: runs }
}

/** Runs the gate; `read` answers each request, counted from 0. */
async function gate(
    read: (request: number, page: number) => WorkflowRunsPage,
    { limit, requestTime = 0 }: { limit?: number; requestTime?: number } = {},
): Promise<{
    error: Error | undefined
    waited: number
    requests: number
    log: string[]
}> {
    let requests = 0
    let waited = 0
    const log: string[] = []
    const error = await requireSuccessfulWorkflows(
        release,
        {
            page: (page) => {
                waited += requestTime
                return read(requests++, page)
            },
            pause: async (milliseconds) => {
                waited += milliseconds
            },
            // The start of the clock has no meaning.
            now: () => 12_345 + waited,
            log: (message) => log.push(message),
        },
        limit,
    ).then(
        () => undefined,
        (failure: unknown) =>
            failure instanceof Error ? failure : new Error(String(failure)),
    )
    return { error, waited, requests, log }
}

function fail(): never {
    throw new Error('gh command failed')
}

function readWorkflow(file: string): Record<string, unknown> {
    const workflow: unknown = Bun.YAML.parse(
        readFileSync(
            new URL(`../../workflows/${file}`, import.meta.url),
            'utf8',
        ),
    )
    if (!isRecord(workflow)) throw new Error(`Invalid workflow ${file}`)
    return workflow
}

function gateRuns(runs: WorkflowRun[]) {
    return gate(() => answer(runs))
}
function recheck(runs: WorkflowRun[]) {
    return gate(() => answer(runs), { limit: recheckWaitMilliseconds })
}

describe('the workflows of the release commit', () => {
    test('accepts the recorded runs of v1.3.2 without waiting', async () => {
        const result = await gateRuns([
            ...others,
            ci(),
            rendering(),
            standards(),
        ])
        expect(result.error).toBeUndefined()
        expect(result.requests).toBe(1)
        expect(result.waited).toBe(0)
        expect(result.log).toEqual([
            `CI: success, attempt 1, ${link(50910971784)}`,
            `Rendering: success, attempt 1, ${link(50910972009)}`,
            `Standards: success, attempt 1, ${link(50910971964)}`,
        ])
    })

    test.each([
        'failure',
        'cancelled',
        'timed_out',
        'action_required',
        'startup_failure',
        'skipped',
        'neutral',
        'stale',
        'a_new_conclusion',
    ])('stops at once on %s', async (conclusion) => {
        const { error, waited } = await gateRuns([
            ci(running),
            rendering({ conclusion }),
            standards(),
        ])
        expect(waited).toBe(0)
        const message = error?.message ?? ''
        expect(message).toContain(release.commit)
        expect(message).toContain(
            `- Rendering: ${conclusion.replaceAll('_', ' ')}, attempt 1, ${link(50910972009)}`,
        )
        expect(message).toContain(start('rendering.yml'))
        // CI still runs: it is listed, but needs no new start.
        expect(message).toContain('- CI: in progress')
        expect(message).not.toContain(start('ci.yml'))
        expect(message).not.toContain('Standards')
    })

    test('stops on a run that waits for an approval', async () => {
        const { error, waited } = await gateRuns([
            ci({ status: 'action_required', conclusion: null }),
            rendering(),
            standards(),
        ])
        expect(waited).toBe(0)
        expect(error?.message).toContain('- CI: action required')
    })

    test('waits for running workflows and logs each change once', async () => {
        const states = [
            { status: 'queued', conclusion: null },
            running,
            running,
            // GitHub can show a finished run without its conclusion.
            { status: 'completed', conclusion: null },
            {},
        ]
        const { error, waited, log } = await gate((request) =>
            answer([ci(states[request]), rendering(), standards()]),
        )
        expect(error).toBeUndefined()
        expect(waited).toBe(4 * workflowPollMilliseconds)
        expect(log.filter((line) => line.startsWith('Waiting'))).toHaveLength(3)
    })

    test('stops when a workflow fails while the gate waits', async () => {
        const { error, waited } = await gate((request) =>
            answer([
                ci(request < 2 ? running : { conclusion: 'cancelled' }),
                rendering(),
                standards(),
            ]),
        )
        expect(waited).toBe(2 * workflowPollMilliseconds)
        expect(error?.message).toContain('- CI: cancelled')
    })

    test('ends the wait with a message that names the running workflow', async () => {
        const { error, waited } = await gateRuns([
            ci(running),
            rendering(),
            standards(),
        ])
        expect(waited).toBe(workflowWaitMilliseconds)
        expect(error?.message).toContain('did not finish within 45 minutes')
        expect(error?.message).toContain(
            `- CI: in progress, attempt 1, ${link(50910971784)}`,
        )
        expect(error?.message).toContain('re-run the failed jobs')
        expect(error?.message).not.toContain('gh workflow run')
    })

    test('counts slow requests towards both limits', async () => {
        const requestTime = 25_000
        const slow = await gate(
            () => answer([ci(running), rendering(), standards()]),
            { requestTime },
        )
        expect(slow.error?.message).toContain('did not finish')
        // Only the last request can pass the limit.
        expect(slow.waited).toBeGreaterThanOrEqual(workflowWaitMilliseconds)
        expect(slow.waited).toBeLessThanOrEqual(
            workflowWaitMilliseconds + requestTime,
        )
        const missing = await gate(() => answer([ci(), rendering()]), {
            requestTime,
        })
        expect(missing.error?.message).toContain('- Standards: no run')
        expect(missing.waited).toBeLessThan(
            missingRunGraceMilliseconds +
                workflowPollMilliseconds +
                requestTime,
        )
    })

    test('checks again after the approval with a short limit', async () => {
        const passed = await recheck([ci(), rendering(), standards()])
        expect(passed.error).toBeUndefined()
        expect(passed.waited).toBe(0)
        const failed = await recheck([
            ci(),
            ci({
                id: 50999999999,
                run_started_at: later,
                conclusion: 'failure',
            }),
            rendering(),
            standards(),
        ])
        expect(failed.waited).toBe(0)
        expect(failed.error?.message).toContain('- CI: failure')
        const open = await recheck([ci(running), rendering(), standards()])
        expect(open.waited).toBe(recheckWaitMilliseconds)
        expect(open.error?.message).toContain('did not finish within 2 minutes')
    })

    test('stops on a missing run and says how to start it for the tag', async () => {
        const { error, waited } = await gateRuns([ci(running), ...others])
        expect(waited).toBe(missingRunGraceMilliseconds)
        expect(error?.message).toContain('- Rendering: no run')
        expect(error?.message).toContain('- Standards: no run')
        expect(error?.message).toContain(start('rendering.yml'))
        expect(error?.message).toContain(start('standards.yml'))
        expect(error?.message).not.toContain(start('ci.yml'))
    })

    test('accepts a run that GitHub lists a moment later', async () => {
        const { error } = await gate((request) =>
            answer([ci(), standards(), ...(request < 2 ? [] : [rendering()])]),
        )
        expect(error).toBeUndefined()
    })
})

describe('the run that counts', () => {
    const newer = { id: 50999999999, run_started_at: later }

    test('takes the latest run in any order of the answer', async () => {
        const failed = ci({ conclusion: 'failure' })
        for (const runs of [
            [failed, ci(newer)],
            [ci(newer), failed],
        ])
            expect(
                // eslint-disable-next-line no-await-in-loop -- each order is a separate check
                (await gateRuns([...runs, rendering(), standards()])).error,
            ).toBeUndefined()
        for (const runs of [
            [ci(), ci({ ...newer, conclusion: 'failure' })],
            [ci({ ...newer, conclusion: 'failure' }), ci()],
        ])
            expect(
                // eslint-disable-next-line no-await-in-loop -- each order is a separate check
                (await gateRuns([...runs, rendering(), standards()])).error
                    ?.message,
            ).toContain(`- CI: failure, attempt 1, ${link(newer.id)}`)
    })

    test('prefers a re-run of the older run over a newer run', async () => {
        const { error } = await gateRuns([
            ci({
                id: 50950000000,
                run_started_at: '2026-12-21T22:30:00Z',
                conclusion: 'failure',
            }),
            ci({ run_attempt: 2, run_started_at: later }),
            rendering(),
            standards(),
        ])
        expect(error).toBeUndefined()
    })

    test('waits for a re-run of a successful run', async () => {
        const { error, waited } = await gate((request) =>
            answer([
                ci(),
                rendering(),
                standards({
                    run_attempt: 2,
                    run_started_at: later,
                    ...(request === 0
                        ? { status: 'queued', conclusion: null }
                        : { conclusion: 'failure' }),
                }),
            ]),
        )
        expect(waited).toBe(workflowPollMilliseconds)
        expect(error?.message).toContain('- Standards: failure, attempt 2')
    })

    test('takes the higher id when two runs started in the same second', async () => {
        const { error } = await gateRuns([
            ci({ id: newer.id }),
            ci({ conclusion: 'cancelled' }),
            rendering(),
            standards(),
        ])
        expect(error).toBeUndefined()
    })

    test('counts a manual start on main or on the release tag', async () => {
        for (const head_branch of ['main', release.tag]) {
            const manual = { ...newer, event: 'workflow_dispatch', head_branch }
            // eslint-disable-next-line no-await-in-loop -- each branch is a separate check
            const { error } = await gateRuns([
                ci(),
                rendering({ conclusion: 'cancelled' }),
                rendering(manual),
                standards(),
            ])
            expect(error).toBeUndefined()
        }
    })

    test.each<[string, Partial<WorkflowRun>]>([
        ['another branch', { head_branch: 'feat/other' }],
        [
            'a manual start on another branch',
            { event: 'workflow_dispatch', head_branch: 'feat/other' },
        ],
        [
            'a manual start on another tag',
            { event: 'workflow_dispatch', head_branch: 'v1.3.1' },
        ],
        ['a run without a branch', { head_branch: null }],
        ['a push to a branch named like the tag', { head_branch: release.tag }],
        ['a pull request', { event: 'pull_request' }],
        ['a schedule', { event: 'schedule' }],
        ['a fork', { head_repository: { full_name: 'other/RentnerPDF' } }],
        ['a deleted fork', { head_repository: null }],
        ['another commit', { head_sha: 'a'.repeat(40) }],
        ['another workflow file', { path: '.github/workflows/ci-copy.yml' }],
    ])('ignores %s', async (_name, overrides) => {
        const ignored = { ...newer, ...overrides }
        const missing = await gateRuns([ci(ignored), rendering(), standards()])
        expect(missing.error?.message).toContain('- CI: no run')
        // Nor does such a run replace the one that counts.
        const failed = ci({ ...ignored, conclusion: 'failure' })
        const passed = await gateRuns([failed, ci(), rendering(), standards()])
        expect(passed.error).toBeUndefined()
    })
})

describe('the answers of GitHub', () => {
    const complete = [ci(), rendering(), standards()]

    test('reads every page before it decides', async () => {
        const fill = Array.from({ length: runsPerPage }, (_, index) =>
            recorded(index + 1, 'fuzz.yml'),
        )
        const pages: number[] = []
        const { error } = await gate((_request, page) => {
            pages.push(page)
            return {
                total_count: fill.length + complete.length,
                workflow_runs: page === 1 ? fill : complete,
            }
        })
        expect(error).toBeUndefined()
        expect(pages).toEqual([1, 2])
    })

    test('never passes on an incomplete list', async () => {
        for (const rest of [[], [recorded(1, 'fuzz.yml')]]) {
            // eslint-disable-next-line no-await-in-loop -- each list is a separate check
            const { error } = await gate((_request, page) => ({
                total_count: 5_000,
                workflow_runs: page === 1 ? complete : rest,
            }))
            expect(error?.message).toContain('could not be read')
            expect(error?.cause).toEqual(
                new Error(
                    'GitHub returned an incomplete list of workflow runs',
                ),
            )
        }
    })

    // Page 1 was read before the change, page 2 after it. Each list misses the
    // failed run, although it seems to have enough entries.
    const fill = Array.from({ length: 2 * runsPerPage }, (_, index) =>
        recorded(index + 1, 'fuzz.yml'),
    )
    const first = [...complete, ...fill.slice(complete.length, runsPerPage)]
    const second = fill.slice(runsPerPage)
    test.each<[string, WorkflowRunsPage[]]>([
        [
            'a deleted run',
            [
                { total_count: 201, workflow_runs: first },
                { total_count: 200, workflow_runs: second },
            ],
        ],
        [
            'a new run',
            [
                { total_count: 200, workflow_runs: first },
                {
                    total_count: 201,
                    workflow_runs: [first.at(-1)!, ...second.slice(1)],
                },
                { total_count: 201, workflow_runs: second.slice(0, 1) },
            ],
        ],
        [
            'a deleted and a new run',
            [
                { total_count: 200, workflow_runs: first },
                {
                    total_count: 200,
                    workflow_runs: [first.at(-1)!, ...second.slice(1)],
                },
            ],
        ],
    ])('reads again when %s shifts the pages', async (_name, pages) => {
        let reads = 0
        const { error, waited } = await gate((_request, page) => {
            if (page === 1) reads++
            if (reads > 1)
                return answer([
                    ...complete,
                    ci({
                        id: 50999999999,
                        run_started_at: later,
                        conclusion: 'failure',
                    }),
                ])
            return pages[page - 1] ?? { total_count: 200, workflow_runs: [] }
        })
        expect(waited).toBe(workflowPollMilliseconds)
        expect(error?.message).toContain('- CI: failure')
    })

    test('tolerates a few failed requests, but not a lasting failure', async () => {
        const recovered = await gate((request) =>
            request < maximumReadFailures - 1 ? fail() : answer(complete),
        )
        expect(recovered.error).toBeUndefined()
        const lasting = await gate(fail)
        expect(lasting.requests).toBe(maximumReadFailures)
        expect(lasting.error?.message).toContain('could not be read')
        expect(lasting.error?.message).toContain('Re-run the failed jobs')
        // Single failures between good answers do not add up.
        const flaky = await gate((request) => {
            if (request % 2 === 0) fail()
            return answer([
                ci(request < 4 * maximumReadFailures ? running : {}),
                rendering(),
                standards(),
            ])
        })
        expect(flaky.error).toBeUndefined()
        expect(flaky.requests).toBeGreaterThan(4 * maximumReadFailures)
    })

    test('validates the shape of the runs', () => {
        expect(isWorkflowRunsPage(answer([...complete, ...others]))).toBe(true)
        expect(isWorkflowRunsPage(answer([]))).toBe(true)
        expect(
            isWorkflowRunsPage(
                answer([
                    ci({
                        head_repository: null,
                        head_branch: null,
                        status: null,
                        conclusion: null,
                    }),
                ]),
            ),
        ).toBe(true)
        for (const value of [
            null,
            [],
            {},
            { total_count: -1, workflow_runs: [] },
            { total_count: '0', workflow_runs: [] },
            { total_count: 0 },
            ...[
                { id: 0 },
                { run_attempt: '1' },
                { run_started_at: 'soon' },
                { path: null },
                { event: null },
                { head_sha: 1 },
                { head_branch: 1 },
                { head_repository: {} },
                { status: 1 },
                { conclusion: undefined },
            ].map((overrides) => ({
                total_count: 1,
                workflow_runs: [{ ...ci(), ...overrides }],
            })),
        ])
            expect(isWorkflowRunsPage(value)).toBe(false)
    })
})

describe('the release workflow', () => {
    test('publishes only after the gate, which reads runs and nothing else', () => {
        const { jobs } = readWorkflow('npm-publish.yml') as {
            jobs: Record<string, Record<string, unknown>>
        }
        expect(jobs.publish?.needs).toEqual([
            'source',
            'workflows',
            'platforms',
            'audit',
        ])
        const steps = jobs.publish?.steps as { run?: string }[]
        function script(text: string) {
            return steps.findIndex(({ run }) => run?.includes(text))
        }
        const repeated = script('release/workflow-runs.ts --recheck')
        expect(repeated).toBeGreaterThan(0)
        expect(repeated).toBeLessThan(script('release/publish.ts'))
        expect(jobs.publish?.if).toBeUndefined()
        const gateJob = jobs.workflows
        expect(gateJob?.needs).toBe('source')
        expect(gateJob?.if).toBeUndefined()
        expect(gateJob?.['continue-on-error']).toBeUndefined()
        expect(gateJob?.permissions).toEqual({
            contents: 'read',
            actions: 'read',
        })
        // Setup and the requests need the rest.
        expect(workflowWaitMilliseconds + 10 * 60_000).toBeLessThanOrEqual(
            Number(gateJob?.['timeout-minutes']) * 60_000,
        )
    })

    test.each(requiredWorkflows.map(({ name, file }) => [name, file]))(
        '%s runs on main and can be started by hand',
        (name, file) => {
            const workflow = readWorkflow(file)
            expect(workflow.name).toBe(name)
            const triggers = workflow.on
            if (!isRecord(triggers)) throw new Error('Expected a trigger map')
            expect(triggers).toHaveProperty('workflow_dispatch')
            expect(triggers.push).toMatchObject({ branches: ['main'] })
        },
    )
})
