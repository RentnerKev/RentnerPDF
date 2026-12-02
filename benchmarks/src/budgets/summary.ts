import { table } from '../lib/format.ts'
import { budgetsPassed, formatValue } from './evaluate.ts'
import type { BudgetOutcome, BudgetStatus, BudgetTier } from './Types/budget.ts'

/** The label and PR body line of the acceptance path (06 – Performance, D-13). */
export const acceptanceLabel = 'performance-regression-accepted'
export const acceptanceLine = 'Performance-Regression-Accepted'

const statusLabel: Record<BudgetStatus, string> = {
    pass: 'pass',
    fail: 'FAIL',
    accepted: 'accepted',
    'not measured': 'NOT MEASURED',
    'no limit': 'no limit',
}

const spread = (outcome: BudgetOutcome): string => {
    if (outcome.samples.length < 2) return '–'
    const low = Math.min(...outcome.samples)
    const high = Math.max(...outcome.samples)
    return `${formatValue(outcome.unit, low)} – ${formatValue(outcome.unit, high)}`
}

const tierTitle: Record<BudgetTier, string> = {
    'pull-request': 'pull-request budgets',
    full: 'all budgets',
}

export const budgetSummary = (
    outcomes: readonly BudgetOutcome[],
    context: {
        readonly platform: string
        readonly repeats: number
        readonly tier?: BudgetTier
    },
): string => {
    const passed = budgetsPassed(outcomes)
    const failing = outcomes.filter((outcome) => outcome.status === 'fail')
    const accepted = outcomes.filter((outcome) => outcome.status === 'accepted')
    return [
        `## Performance budgets (${context.platform}, ${tierTitle[context.tier ?? 'full']})`,
        '',
        passed
            ? 'All budgets hold.'
            : 'Budgets failed. Fix the regression, or accept it explicitly (below).',
        '',
        table(
            ['Budget', 'Status', 'Value', 'Repeats', 'Detail'],
            outcomes.map((outcome) => [
                outcome.id,
                statusLabel[outcome.status],
                outcome.value === undefined
                    ? '–'
                    : formatValue(outcome.unit, outcome.value),
                spread(outcome),
                outcome.detail,
            ]),
        ),
        '',
        `Value: the median of ${context.repeats} harness repeats per budget (the minimum for heap peaks, whose noise only adds); binary sizes are measured once. Tolerances and their variance measurements: \`benchmarks/budgets.json\` and docs/planning/06-performance.md (D-13).`,
        ...(accepted.length === 0
            ? []
            : [
                  '',
                  '### Accepted regressions',
                  '',
                  ...accepted.map(
                      (outcome) =>
                          `- ${outcome.id}: ${outcome.justification ?? ''}`,
                  ),
              ]),
        ...(failing.length === 0
            ? []
            : [
                  '',
                  '### How to accept a regression',
                  '',
                  `A maintainer adds the \`${acceptanceLabel}\` label to the pull request, and the PR body names every failing budget with a justification, one line each:`,
                  '',
                  '```',
                  ...failing.map(
                      (outcome) =>
                          `${acceptanceLine}: ${outcome.id}: <why the regression is worth it>`,
                  ),
                  '```',
                  '',
                  'Update the baseline in `benchmarks/budgets.json` in the same pull request (`bun run bench:budgets --from <measurements.json> --update` with the artifact of this run), so later pull requests compare against the new value; a raised baseline needs the same acceptance.',
              ]),
        '',
    ].join('\n')
}
