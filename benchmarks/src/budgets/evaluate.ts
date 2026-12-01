import { formatBytes, formatMs } from '../lib/format.ts'
import { percentile } from '../lib/stats.ts'
import type {
    Acceptance,
    Budget,
    BudgetFile,
    BudgetOutcome,
    BudgetPlatform,
    PlatformLimit,
} from './Types/budget.ts'

export const median = (values: readonly number[]): number =>
    percentile(
        values.toSorted((a, b) => a - b),
        0.5,
    )

/** The repeats of `budget` combined: their median, or their minimum. */
export const aggregateOf = (
    budget: Pick<Budget, 'aggregate'>,
    values: readonly number[],
): number => (budget.aggregate === 'min' ? Math.min(...values) : median(values))

/** The effective limit: the lower of the baseline bound and `max`. */
export const limitOf = (
    limit: PlatformLimit | undefined,
): number | undefined => {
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
export const isLoosened = (
    current: PlatformLimit | undefined,
    base: PlatformLimit | undefined,
): boolean => {
    const before = limitOf(base)
    if (before === undefined) return false
    const after = limitOf(current)
    return after === undefined || after > before
}

export const formatValue = (unit: Budget['unit'], value: number): string => {
    if (unit === 'bytes') return formatBytes(value)
    if (unit === 'ms') return formatMs(value)
    return `${value.toFixed(3)}×`
}

const describeLimit = (unit: Budget['unit'], limit: PlatformLimit): string => {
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

export interface Evaluation {
    readonly file: BudgetFile
    /** The budget file of the base branch, for loosened budgets. */
    readonly base?: BudgetFile
    readonly platform: BudgetPlatform
    /** Budget id to the value of each repeat. */
    readonly samples: Readonly<Record<string, readonly number[]>>
    readonly acceptance: Acceptance
}

const accepted = (acceptance: Acceptance, id: string): string | undefined =>
    acceptance.label ? acceptance.justifications[id] : undefined

const evaluateOne = (
    budget: Budget,
    { base, platform, samples, acceptance }: Evaluation,
): BudgetOutcome => {
    const limit = budget.platforms[platform]
    const before = base?.budgets.find((entry) => entry.id === budget.id)
    const loosened = isLoosened(limit, before?.platforms[platform])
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
        return { ...common, status: 'no limit', detail: `no ${platform} limit` }
    }
    if (values.length === 0) {
        return {
            ...common,
            status: 'not measured',
            limit: effective,
            detail: 'no value: the run failed or did not pass the gate',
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

/** Every budget of the file, plus budgets that the file removed. */
export const evaluateBudgets = (evaluation: Evaluation): BudgetOutcome[] => {
    const { file, base, platform, acceptance } = evaluation
    const current = new Set(file.budgets.map((budget) => budget.id))
    const removed = (base?.budgets ?? [])
        .filter(
            (budget) =>
                !current.has(budget.id) &&
                limitOf(budget.platforms[platform]) !== undefined,
        )
        .map((budget): BudgetOutcome => {
            const justification = accepted(acceptance, budget.id)
            return {
                id: budget.id,
                description: budget.description,
                unit: budget.unit,
                samples: [],
                loosened: true,
                status: justification === undefined ? 'fail' : 'accepted',
                justification,
                detail: 'the budget was removed',
            }
        })
    return [
        ...file.budgets.map((budget) => evaluateOne(budget, evaluation)),
        ...removed,
    ]
}

/** The check passes when no budget failed or went unmeasured. */
export const budgetsPassed = (outcomes: readonly BudgetOutcome[]): boolean =>
    outcomes.every(
        (outcome) =>
            outcome.status !== 'fail' && outcome.status !== 'not measured',
    )

/** Sets the measured values as the platform's baselines; keeps tolerances. */
export const updateBaselines = (
    file: BudgetFile,
    platform: BudgetPlatform,
    samples: Readonly<Record<string, readonly number[]>>,
): BudgetFile => ({
    ...file,
    budgets: file.budgets.map((budget) => {
        const limit = budget.platforms[platform]
        const values = samples[budget.id] ?? []
        if (limit?.baseline === undefined || values.length === 0) return budget
        const baseline = aggregateOf(budget, values)
        return {
            ...budget,
            platforms: {
                ...budget.platforms,
                [platform]: {
                    ...limit,
                    baseline:
                        budget.unit === 'bytes'
                            ? Math.round(baseline)
                            : Number(baseline.toPrecision(4)),
                },
            },
        }
    }),
})
