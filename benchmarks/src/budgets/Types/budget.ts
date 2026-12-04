import type { LibraryId } from '../../adapters/Types/adapter.ts'
import type { Runtime } from '../../measure/Types/result.ts'
import type { ScenarioId } from '../../scenarios/Types/scenario.ts'

/** Platforms with their own baselines; CI checks Linux and Windows. */
export type BudgetPlatform = 'linux' | 'windows'

/**
 * Where a budget is checked: `pull-request` budgets on every pull request
 * and main push (they take seconds and hold on shared runners), and every
 * budget in the full run (weekly and on demand), which also measures the
 * scenarios that take minutes or need a competitor library.
 */
export type BudgetTier = 'pull-request' | 'full'

/** A size of the local build: native binary, WASM module, gzipped module. */
export interface BinaryMetric {
    readonly kind: 'binary-size'
    readonly binary: 'native' | 'wasm' | 'wasm-gzip'
}

/** Fields of one harness record the budgets can read. */
export type RecordField =
    | 'warm-median'
    | 'peak-rss'
    | 'render-heap'
    | 'drift-p99'
    | 'event-loop-p99'
    | 'batch-wall'
    | 'batch-peak-rss'

/** One value of one harness record (library, scenario, runtime). */
export interface RecordMetric {
    readonly kind: 'record'
    readonly library: LibraryId
    readonly scenario: ScenarioId
    readonly runtime: Runtime
    readonly field: RecordField
}

/**
 * The quotient of two records measured on the same runner in one harness
 * invocation, such as RentnerPDF's time over pdfmake's.
 */
export interface RatioMetric {
    readonly kind: 'ratio'
    readonly numerator: RecordMetric
    readonly denominator: RecordMetric
}

export type BudgetMetric = BinaryMetric | RecordMetric | RatioMetric

/**
 * The limit on one platform: `baseline × (1 + tolerance)` for budgets that
 * track a committed baseline, `max` for an absolute bound.
 */
export interface PlatformLimit {
    readonly baseline?: number
    readonly tolerance?: number
    readonly max?: number
}

export interface Budget {
    readonly id: string
    readonly description: string
    readonly unit: 'bytes' | 'ms' | 'ratio'
    readonly metric: BudgetMetric
    readonly platforms: Partial<Record<BudgetPlatform, PlatformLimit>>
    /**
     * How the repeats combine: the median (default), or the minimum for
     * peaks whose noise only adds (a garbage collection that runs late
     * raises a heap peak, never lowers it).
     */
    readonly aggregate?: 'median' | 'min'
    /** Where the budget is checked; `full` (the full run only) by default. */
    readonly tier?: BudgetTier
    /** The variance measurements that justify the tolerance. */
    readonly variance: string
}

export interface BudgetFile {
    /** Harness runs per check; their median (or minimum) is compared. */
    readonly repeats: number
    readonly budgets: readonly Budget[]
}

/** Accepted regressions: a maintainer's label plus a line per budget. */
export interface Acceptance {
    /** The acceptance label is on the pull request. */
    readonly label: boolean
    /** Budget id to the justification from the PR body. */
    readonly justifications: Readonly<Record<string, string>>
}

/** Every value measured for the budgets, per repeat. */
export interface Measurements {
    readonly platform: string
    readonly date: string
    readonly commit: string | null
    /** Budget id to the value of each repeat (binary sizes: one value). */
    readonly samples: Readonly<Record<string, readonly number[]>>
}

export type BudgetStatus =
    'pass' | 'fail' | 'accepted' | 'not measured' | 'no limit'

export interface BudgetOutcome {
    readonly id: string
    readonly description: string
    readonly unit: Budget['unit']
    readonly status: BudgetStatus
    /** The repeats combined by the budget's `aggregate`. */
    readonly value?: number
    readonly samples: readonly number[]
    readonly limit?: number
    readonly baseline?: number
    /** The budget is looser than on the base branch. */
    readonly loosened: boolean
    readonly justification?: string
    readonly detail: string
}
