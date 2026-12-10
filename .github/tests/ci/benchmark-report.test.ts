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
        measure: { steps: { run?: string }[] }
        publish: { steps: { run?: string }[] }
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

test('release reporting measures the RentnerPDF candidate and reads the baseline from the published commit', () => {
    const measure = workflow.jobs.measure.steps.map(({ run }) => run).join('\n')
    const publish = workflow.jobs.publish.steps.map(({ run }) => run).join('\n')
    expect(measure.match(/bun run bench --scenario/g)).toHaveLength(1)
    expect(measure).toContain('--library rentnerpdf,rentnerpdf-wasm')
    expect(publish).toContain(
        'git show "$BASELINE_SHA:docs/benchmark-results.json"',
    )
    expect(publish).toContain('--published-baseline "$baseline"')
})
