import { expect, test } from 'bun:test'
import { readFileSync } from 'node:fs'

const workflow = Bun.YAML.parse(
    readFileSync(
        new URL('../../workflows/benchmark-report.yml', import.meta.url),
        'utf8',
    ),
) as {
    concurrency: { group: string; 'cancel-in-progress': boolean }
    jobs: {
        viewer: { steps: { run?: string }[] }
        measure: { steps: { run?: string }[] }
        publish: { needs: string[]; steps: { run?: string }[] }
    }
}

/** Resolves `github.a.b || github.c` as GitHub does for these operands. */
const evaluate = (expression: string, github: object): string => {
    for (const operand of expression.split('||')) {
        const value = operand
            .trim()
            .split('.')
            .slice(1)
            .reduce<unknown>(
                (object, key) =>
                    (object as Record<string, unknown> | undefined)?.[key],
                github,
            )
        if ((typeof value === 'string' && value) || typeof value === 'number') {
            return String(value)
        }
    }
    return ''
}

/** The concurrency group of a `labeled` event on pull request 7. */
const groupFor = (label: string) =>
    workflow.concurrency.group.replaceAll(
        /\$\{\{(.+?)\}\}/g,
        (_, expression: string) =>
            evaluate(expression, {
                event_name: 'pull_request',
                ref: 'refs/pull/7/merge',
                event: { pull_request: { number: 7 }, label: { name: label } },
            }),
    )

test('another label on the pull request does not cancel a benchmark run', () => {
    expect(workflow.concurrency['cancel-in-progress']).toBe(true)
    expect(groupFor('performance-regression-accepted')).not.toBe(
        groupFor('benchmark-report'),
    )
    // Adding the label again still replaces the earlier request.
    expect(groupFor('benchmark-report')).toBe(groupFor('benchmark-report'))
    expect(groupFor('benchmark-report')).toContain('-7-')
})

test('release reporting measures baseline and candidate on one runner and publishes the pairs', () => {
    const measure = workflow.jobs.measure.steps.map(({ run }) => run).join('\n')
    const publish = workflow.jobs.publish.steps.map(({ run }) => run).join('\n')
    // One RentnerPDF command measures both revisions, in alternating order.
    expect(measure).toContain('for variant in "${order[@]}"; do')
    expect(measure).toContain('order=(candidate baseline)')
    expect(measure).toContain('--library rentnerpdf,rentnerpdf-wasm')
    expect(measure).toContain(
        'git -C candidate worktree add --detach "$GITHUB_WORKSPACE/baseline" "$BASELINE_SHA"',
    )
    // Both revisions use the candidate's harness.
    expect(measure).toContain(
        'git -C candidate archive HEAD benchmarks fixtures/fonts | tar -xf - -C baseline',
    )
    // The report checks which commit each side measured.
    expect(publish).toContain(
        `jq -e --arg sha "$BASELINE_SHA" '.environment.commit == $sha' "$group/baseline.json"`,
    )
    expect(publish).toContain(
        `jq -e --arg sha "$CANDIDATE_SHA" '.environment.commit == $sha' "$group/candidate.json"`,
    )
    expect(publish).not.toContain('--published-baseline')
})

test('the live preview of both revisions is measured in one viewer job', () => {
    const viewer = workflow.jobs.viewer.steps.map(({ run }) => run).join('\n')
    // Inside the checkout, the baseline's imports resolve from the root
    // node_modules; below RUNNER_TEMP they do not resolve at all.
    expect(viewer).toContain('export RENTNERPDF_BASELINE=rentnerpdf-baseline')
    expect(viewer).not.toContain('RENTNERPDF_BASELINE="$RUNNER_TEMP')
    for (const variant of ['baseline', 'candidate'])
        expect(viewer).toContain(
            `"$builds/benchmark-build-${variant}/benchmark-engines.tar"`,
        )
    expect(workflow.jobs.publish.needs).toContain('viewer')
})
