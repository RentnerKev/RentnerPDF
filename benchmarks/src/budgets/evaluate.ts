import { formatBytes, formatMs } from '../lib/format.ts'
import { percentile } from '../lib/stats.ts'
import type { Acceptance } from './Types/acceptance.types.ts'
import type {
    Budget,
    BudgetFile,
    BudgetOutcome,
    BudgetPlatform,
    BudgetTier,
    PlatformLimit,
} from './Types/budget.types.ts'

/** A budget's tier; budgets without one run in the full run only. */
function tierOf(budget: Pick<Budget, 'tier'>): BudgetTier {
    return budget.tier ?? 'full'
}

/** Whether a run of `tier` checks `budget`: the full run checks all. */
export function inTier(budget: Pick<Budget, 'tier'>, tier: BudgetTier) {
    return tier === 'full' || tierOf(budget) === 'pull-request'
}

/**
 * Whether a budget left the pull-request checks: checked on every pull
 * request on the base branch, in the full run only now. That loosens it
 * like a higher limit does.
 */
export function isDemoted(
    budget: Pick<Budget, 'tier'>,
    before: Pick<Budget, 'tier'> | undefined,
): boolean {
    return (
        before !== undefined &&
        tierOf(before) === 'pull-request' &&
        tierOf(budget) === 'full'
    )
}

/** Whether a budget has no limit on any platform yet, only measurements. */
export function needsFirstLimit(budget: Pick<Budget, 'platforms'>): boolean {
    return Object.keys(budget.platforms).length === 0
}

export function median(values: readonly number[]): number {
    return percentile(
        values.toSorted((a, b) => a - b),
        0.5,
    )
}

/** The repeats of `budget` combined: their median, or their minimum. */
export function aggregateOf(
    budget: Pick<Budget, 'aggregate'>,
    values: readonly number[],
): number {
    return budget.aggregate === 'min' ? Math.min(...values) : median(values)
}

/** The effective limit: the lower of the baseline bound and `max`. */
export function limitOf(limit: PlatformLimit | undefined): number | undefined {
    if (limit === undefined) return undefined
    const bounds = [
        ...(limit.baseline === undefined || limit.tolerance === undefined
            ? []
            : [limit.baseline * (1 + limit.tolerance)]),
        ...(limit.max === undefined ? [] : [limit.max]),
    ]
    return bounds.length === 0 ? undefined : Math.min(...bounds)
}

/**
 * Whether a budget is looser than on the base branch: a higher effective
 * limit, or a limit that was removed. New budgets only tighten.
 */
export function isLoosened(
    current: PlatformLimit | undefined,
    base: PlatformLimit | undefined,
): boolean {
    const before = limitOf(base)
    if (before === undefined) return false
    const after = limitOf(current)
    return after === undefined || after > before
}

export function formatValue(unit: Budget['unit'], value: number): string {
    if (unit === 'bytes') return formatBytes(value)
    if (unit === 'ms') return formatMs(value)
    return `${value.toFixed(3)}×`
}

function describeLimit(unit: Budget['unit'], limit: PlatformLimit): string {
    const parts = [
        ...(limit.baseline === undefined || limit.tolerance === undefined
            ? []
            : [
                  `baseline ${formatValue(unit, limit.baseline)} + ${Math.round(limit.tolerance * 100)} %`,
              ]),
        ...(limit.max === undefined
            ? []
            : [`max ${formatValue(unit, limit.max)}`]),
    ]
    return parts.join(', ')
}

interface Evaluation {
    readonly file: BudgetFile
    /** The budget file of the base branch, for loosened budgets. */
    readonly base?: BudgetFile
    readonly platform: BudgetPlatform
    /** Budget id to the value of each repeat. */
    readonly samples: Readonly<Record<string, readonly number[]>>
    readonly acceptance: Acceptance
    /** The budgets this run checks; `full` (all) by default. */
    readonly tier?: BudgetTier
}

function accepted(acceptance: Acceptance, id: string): string | undefined {
    return acceptance.label ? acceptance.justifications[id] : undefined
}

const noValue = 'no value: the run failed or did not pass the gate'

function evaluateOne(
    budget: Budget,
    { base, platform, samples, acceptance }: Evaluation,
): BudgetOutcome {
    const limit = budget.platforms[platform]
    const before = base?.budgets.find((entry) => entry.id === budget.id)
    const loosened =
        isLoosened(limit, before?.platforms[platform]) ||
        (isDemoted(budget, before) &&
            limitOf(before?.platforms[platform]) !== undefined)
    const values = samples[budget.id] ?? []
    const justification = accepted(acceptance, budget.id)
    const common = {
        id: budget.id,
        description: budget.description,
        unit: budget.unit,
        samples: values,
        loosened,
        ...(justification === undefined ? {} : { justification }),
        ...(limit?.baseline === undefined ? {} : { baseline: limit.baseline }),
    }
    const effective = limitOf(limit)
    if (limit === undefined || effective === undefined) {
        if (loosened) {
            return {
                ...common,
                status: justification === undefined ? 'fail' : 'accepted',
                detail: `the ${platform} limit was removed`,
            }
        }
        // A run that exists to collect the first value has to have one.
        if (values.length === 0 && needsFirstLimit(budget)) {
            return { ...common, status: 'not measured', detail: noValue }
        }
        return {
            ...common,
            status: 'no limit',
            ...(values.length === 0
                ? {}
                : { value: aggregateOf(budget, values) }),
            detail: `no ${platform} limit`,
        }
    }
    if (values.length === 0) {
        return {
            ...common,
            status: 'not measured',
            limit: effective,
            detail: noValue,
        }
    }
    const value = aggregateOf(budget, values)
    const exceeded = value > effective
    const comparison = `${formatValue(budget.unit, value)} ${exceeded ? '>' : '≤'} ${formatValue(budget.unit, effective)} (${describeLimit(budget.unit, limit)})`
    const reasons = [
        ...(exceeded ? ['over budget'] : []),
        ...(loosened ? ['looser than on the base branch'] : []),
    ]
    let status: BudgetOutcome['status'] = 'pass'
    if (reasons.length > 0) {
        status = justification === undefined ? 'fail' : 'accepted'
    }
    return {
        ...common,
        status,
        value,
        limit: effective,
        detail:
            reasons.length === 0
                ? comparison
                : `${comparison}; ${reasons.join(', ')}`,
    }
}

/**
 * Every budget of the file that the run's tier checks, plus budgets that
 * the file removed or (in a pull-request run) moved to the full run.
 */
export function evaluateBudgets(evaluation: Evaluation): BudgetOutcome[] {
    const { file, base, platform, acceptance } = evaluation
    const tier = evaluation.tier ?? 'full'
    const current = new Set(file.budgets.map((budget) => budget.id))
    function unchecked(budget: Budget, detail: string): BudgetOutcome {
        const justification = accepted(acceptance, budget.id)
        return {
            id: budget.id,
            description: budget.description,
            unit: budget.unit,
            samples: [],
            loosened: true,
            status: justification === undefined ? 'fail' : 'accepted',
            justification,
            detail,
        }
    }
    const removed = (base?.budgets ?? [])
        .filter(
            (budget) =>
                !current.has(budget.id) &&
                limitOf(budget.platforms[platform]) !== undefined,
        )
        .map((budget) => unchecked(budget, 'the budget was removed'))
    const demoted = file.budgets
        .filter((budget) => {
            const before = base?.budgets.find((entry) => entry.id === budget.id)
            return (
                !inTier(budget, tier) &&
                isDemoted(budget, before) &&
                limitOf(before?.platforms[platform]) !== undefined
            )
        })
        .map((budget) =>
            unchecked(
                budget,
                'moved from the pull-request checks to the full run',
            ),
        )
    return [
        ...file.budgets
            .filter((budget) => inTier(budget, tier))
            .map((budget) => evaluateOne(budget, evaluation)),
        ...demoted,
        ...removed,
    ]
}

/** The check passes when no budget failed or went unmeasured. */
export function budgetsPassed(outcomes: readonly BudgetOutcome[]): boolean {
    return outcomes.every(
        (outcome) =>
            outcome.status !== 'fail' && outcome.status !== 'not measured',
    )
}

/** The measured value of a budget as a baseline. */
function baselineOf(budget: Budget, values: readonly number[]): number {
    const value = aggregateOf(budget, values)
    return budget.unit === 'bytes'
        ? Math.round(value)
        : Number(value.toPrecision(4))
}

/**
 * The measured budgets without any limit, each with the baseline that its
 * first limit needs. {@link updateBaselines} leaves them out: the limit
 * also needs a tolerance, which the variance of the runs decides.
 */
export function firstBaselines(
    file: BudgetFile,
    samples: Readonly<Record<string, readonly number[]>>,
): { readonly id: string; readonly baseline: number }[] {
    return file.budgets.flatMap((budget) => {
        const values = samples[budget.id] ?? []
        return needsFirstLimit(budget) && values.length > 0
            ? [{ id: budget.id, baseline: baselineOf(budget, values) }]
            : []
    })
}

/**
 * Sets the measured values as the platform's baselines; keeps tolerances,
 * and budgets that have no baseline there.
 */
export function updateBaselines(
    file: BudgetFile,
    platform: BudgetPlatform,
    samples: Readonly<Record<string, readonly number[]>>,
): BudgetFile {
    return {
        ...file,
        budgets: file.budgets.map((budget) => {
            const limit = budget.platforms[platform]
            const values = samples[budget.id] ?? []
            if (limit?.baseline === undefined || values.length === 0)
                return budget
            return {
                ...budget,
                platforms: {
                    ...budget.platforms,
                    [platform]: {
                        ...limit,
                        baseline: baselineOf(budget, values),
                    },
                },
            }
        }),
    }
}
