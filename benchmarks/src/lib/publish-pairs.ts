import type {
    MassPoint,
    PairRound,
    RunRecord,
    ServerResult,
} from '../measure/Types/result.types.ts'
import { formatBytes, formatMs, formatRate, table } from './format.ts'
import { median } from './pair-rounds.ts'
import type { Pair, ReleaseComparison } from './release-comparison.ts'
import { isMassPoint, isServerMeasurement } from './results.ts'

/** The figures of one S8 batch or S13 server that a release pair compares. */
interface LoadFigures {
    readonly rate: number
    readonly cpuMsPerPdf: number
    /** CPU time per second: how many cores the process got on average. */
    readonly cores: number
    readonly maxRssBytes: number
    readonly driftP99Ms?: number
}

type Figure = keyof LoadFigures

function batchFigures(batch: MassPoint): LoadFigures {
    return {
        rate: batch.docsPerSecond,
        cpuMsPerPdf: batch.cpuMsPerDocument,
        cores: (batch.cpuMsPerDocument * batch.documents) / batch.wallMs,
        maxRssBytes: batch.maxRssBytes,
    }
}

function serverFigures(server: ServerResult): LoadFigures {
    return {
        rate: server.pdfsPerSecond,
        cpuMsPerPdf: server.cpuMs / server.pdfs,
        cores: server.cpuMs / server.durationMs,
        maxRssBytes: server.maxRssBytes,
        driftP99Ms: server.drift.p99Ms,
    }
}

function roundFigures(
    { mass, server }: PairRound,
    scenario: RunRecord['scenario'],
): LoadFigures | undefined {
    if (scenario === 's8' && isMassPoint(mass)) return batchFigures(mass)
    if (scenario === 's13' && isServerMeasurement(server))
        return serverFigures(server)
    return undefined
}

/**
 * The rounds of both releases, matched by their position; empty for results
 * that measured each release once.
 */
export function pairedRounds({
    baseline,
    candidate,
}: Pair<RunRecord>): Pair<LoadFigures>[] {
    const before = baseline.rounds ?? []
    const after = candidate.rounds ?? []
    const context = `${baseline.scenario}/${baseline.runtime}/${baseline.library}`
    if (before.length !== after.length)
        throw new Error(
            `The releases ran a different number of rounds for ${context}`,
        )
    return before.map((round, index) => {
        const other = after[index]!
        const figures = {
            baseline: roundFigures(round, baseline.scenario),
            candidate: roundFigures(other, candidate.scenario),
        }
        if (
            round.first === other.first ||
            !figures.baseline ||
            !figures.candidate
        )
            throw new Error(`Invalid round ${index + 1} for ${context}`)
        return { baseline: figures.baseline, candidate: figures.candidate }
    })
}

/** The candidate's figure over the baseline's in every round. */
function ratios(rounds: readonly Pair<LoadFigures>[], figure: Figure) {
    return rounds.map(
        ({ baseline, candidate }) =>
            (candidate[figure] ?? Number.NaN) /
            (baseline[figure] ?? Number.NaN),
    )
}

/**
 * The median change; undefined when a round has none, for example because
 * the baseline's timer had no drift.
 */
function medianChange(changes: readonly number[]): number | undefined {
    return changes.every(Number.isFinite) ? median(changes) : undefined
}

/**
 * The candidate's record with the focus figures that its rounds support:
 * the baseline's median times the median change within a round. Speed that
 * the machine gains or loses over the rounds cancels out in it. A figure
 * without such a change keeps the candidate's own median.
 */
export function pairedCandidate(pair: Pair<RunRecord>): RunRecord {
    const rounds = pairedRounds(pair)
    if (rounds.length === 0) return pair.candidate
    const { baseline, candidate } = pair
    function projected(figure: Figure, before: number, after: number) {
        const change = medianChange(ratios(rounds, figure))
        return change === undefined ? after : before * change
    }
    if (baseline.server && candidate.server) {
        const { drift, pdfsPerSecond } = baseline.server
        return {
            ...candidate,
            server: {
                ...candidate.server,
                pdfsPerSecond: projected(
                    'rate',
                    pdfsPerSecond,
                    candidate.server.pdfsPerSecond,
                ),
                drift: {
                    ...candidate.server.drift,
                    p99Ms: projected(
                        'driftP99Ms',
                        drift.p99Ms,
                        candidate.server.drift.p99Ms,
                    ),
                },
            },
        }
    }
    const batch = baseline.rounds?.[0]?.mass
    function same(point: MassPoint) {
        return (
            point.documents === batch?.documents &&
            point.workers === batch.workers &&
            point.eInvoice !== true
        )
    }
    const before = baseline.mass?.find(same)
    const after = candidate.mass?.find(same)
    if (!before || !after)
        throw new Error('The rounds repeat no batch of the S8 record')
    const batchChange: MassPoint = {
        ...after,
        docsPerSecond: projected(
            'rate',
            before.docsPerSecond,
            after.docsPerSecond,
        ),
        maxRssBytes: projected(
            'maxRssBytes',
            before.maxRssBytes,
            after.maxRssBytes,
        ),
    }
    return {
        ...candidate,
        mass: candidate.mass?.map((point) =>
            point === after ? batchChange : point,
        ),
    }
}

function percent(ratio: number): string {
    const change = ((ratio - 1) * 100).toFixed(1)
    // A rounded zero has no sign.
    return `${Number(change) > 0 ? '+' : ''}${Number(change) === 0 ? '0.0' : change}%`
}

function runtimeName({ runtime }: RunRecord): string {
    return runtime === 'node' ? 'Node.js' : 'Bun'
}

const figureRows: Readonly<
    Record<
        's8' | 's13',
        readonly (readonly [string, Figure, (value: number) => string])[]
    >
> = {
    s8: [
        ['Docs/s', 'rate', formatRate],
        ['CPU per invoice', 'cpuMsPerPdf', formatMs],
        ['CPU cores in use', 'cores', formatRate],
        ['Peak RSS', 'maxRssBytes', formatBytes],
    ],
    s13: [
        ['Timer drift p99', 'driftP99Ms', formatMs],
        ['PDFs/s', 'rate', formatRate],
        ['CPU per PDF', 'cpuMsPerPdf', formatMs],
        ['CPU cores in use', 'cores', formatRate],
    ],
}

/** The rounds of the native engine, as their medians and paired changes. */
export function pairedRoundsSection(
    scenario: 's8' | 's13',
    pairs: readonly Pair<RunRecord>[],
): string[] {
    const measured = pairs
        .map((pair) => ({ pair, rounds: pairedRounds(pair) }))
        .filter(({ rounds }) => rounds.length > 0)
    const [first] = measured
    if (first === undefined) return []
    const workload =
        scenario === 's8' ? 'batch of 10,000 invoices' : 'HTTP server'
    return [
        `### ${scenario.toUpperCase()} rounds`,
        '',
        `Both releases ran the ${workload} on the native engine ${first.rounds.length} times in turns. The release that runs first changes with every round. The table above shows the medians of these rounds for the ${workload}. Change is the median of the changes within each round, and the spread is the lowest and the highest of them. If the spread includes 0%, the rounds show no clear difference between the releases.`,
        '',
        table(
            ['Runtime', 'Figure', 'Median', 'Change', 'Spread'],
            measured.flatMap(({ pair, rounds }) =>
                figureRows[scenario].map(([name, figure, format]) => {
                    function side(id: 'baseline' | 'candidate') {
                        return format(
                            median(
                                rounds.map(
                                    (round) => round[id][figure] ?? Number.NaN,
                                ),
                            ),
                        )
                    }
                    const changes = ratios(rounds, figure)
                    const change = medianChange(changes)
                    const spread = `${percent(Math.min(...changes))} to ${percent(Math.max(...changes))}`
                    return [
                        runtimeName(pair.baseline),
                        name,
                        `${side('baseline')} → ${side('candidate')}`,
                        change === undefined ? '–' : percent(change),
                        change === undefined ? '–' : spread,
                    ]
                }),
            ),
        ),
        '',
    ]
}

/** Differences up to this share are normal between two runs. */
const tolerance = 0.05

/** The long batch; the others take under a second, too short to compare. */
function longBatch({ mass }: RunRecord): MassPoint | undefined {
    return mass?.find(
        ({ documents, eInvoice }) => documents === 10_000 && eInvoice !== true,
    )
}

function compared(pair: Pair<RunRecord>): Pair<LoadFigures>[] {
    const rounds = pairedRounds(pair)
    if (rounds.length > 0) return rounds
    const { baseline, candidate } = pair
    if (baseline.server && candidate.server)
        return [
            {
                baseline: serverFigures(baseline.server),
                candidate: serverFigures(candidate.server),
            },
        ]
    const before = longBatch(baseline)
    const after = longBatch(candidate)
    return before && after
        ? [{ baseline: batchFigures(before), candidate: batchFigures(after) }]
        : []
}

/**
 * Names the measurements in which a release got more CPU cores although its
 * PDFs cost the same CPU time. Then the machine can be the reason for a
 * change in speed, for example because another process used a core.
 */
export function coreWarnings(
    pairs: readonly Pair<RunRecord>[],
    { baseline, candidate }: Pick<ReleaseComparison, 'baseline' | 'candidate'>,
): string[] {
    const warnings = pairs.flatMap((pair) => {
        const rounds = compared(pair)
        if (rounds.length === 0) return []
        const cores = medianChange(ratios(rounds, 'cores'))
        const cpu = medianChange(ratios(rounds, 'cpuMsPerPdf'))
        if (
            cores === undefined ||
            cpu === undefined ||
            Math.abs(cores - 1) <= tolerance ||
            Math.abs(cpu - 1) > tolerance
        )
            return []
        function used(id: 'baseline' | 'candidate') {
            return formatRate(median(rounds.map((round) => round[id].cores)))
        }
        const engine =
            pair.baseline.library === 'rentnerpdf' ? 'Native' : 'WASM'
        return [
            `> - ${runtimeName(pair.baseline)}, ${engine}: ${used('baseline')} CPU cores for v${baseline.version}, ${used('candidate')} for v${candidate.version}`,
        ]
    })
    if (warnings.length === 0) return []
    return [
        '> [!WARNING]',
        '> The releases used a different number of CPU cores, but the same CPU time per PDF. The difference in speed can come from the runner instead of the release:',
        '>',
        ...warnings,
        '',
    ]
}
