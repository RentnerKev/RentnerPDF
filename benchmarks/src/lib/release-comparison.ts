import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from '../measure/Types/result.types.ts'
import { isScenarioId, scenarioIds } from '../scenarios/index.ts'
import manifest from '../../package.json' with { type: 'json' }
import { focusAreas, focusValue, referenceIds } from './publish-focus.ts'
import { pairedRounds } from './publish-pairs.ts'
import { isRecord } from './record.ts'
import { isBenchmarkResults } from './results.ts'

export interface Pair<T> {
    readonly baseline: T
    readonly candidate: T
}

interface ReleaseBenchmarkGroup extends Pair<BenchmarkResults> {
    readonly comparison?: BenchmarkResults
}

export const releaseEngines = ['rentnerpdf', 'rentnerpdf-wasm'] as const
export const releaseRuntimes = ['node', 'bun'] as const

function releaseEngine(id: string): boolean {
    return releaseEngines.some((engine) => engine === id)
}

function recordKey({ scenario, runtime, library }: RunRecord): string {
    return `${scenario}/${runtime}/${library}`
}

/** Matches identical workloads even when the two runs wrote them in a different order. */
export function pairByKey<T>(
    { baseline, candidate }: Pair<readonly T[]>,
    key: (value: T) => string,
    context: string,
): Pair<T>[] {
    function index(items: readonly T[], side: string) {
        const indexed = new Map<string, T>()
        for (const item of items) {
            const id = key(item)
            if (indexed.has(id))
                throw new Error(`Duplicate ${context} in ${side}: ${id}`)
            indexed.set(id, item)
        }
        return indexed
    }
    const before = index(baseline, 'baseline')
    const after = index(candidate, 'candidate')
    for (const id of after.keys()) {
        if (!before.has(id))
            throw new Error(`Missing baseline ${context}: ${id}`)
    }
    return [...before].map(([id, value]) => {
        const other = after.get(id)
        if (other === undefined)
            throw new Error(`Missing candidate ${context}: ${id}`)
        return { baseline: value, candidate: other }
    })
}

function stableVersion(library: LibraryInfo): string {
    const version = library.version.replace(/ \(local build\)$/, '')
    if (
        library.packageName !== '@rentnerkev/pdf' ||
        !/^(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/.test(version)
    ) {
        throw new Error(
            `Expected a stable @rentnerkev/pdf build for ${library.id}, got ${library.version}`,
        )
    }
    return version
}

function rank(record: RunRecord): number {
    return (
        scenarioIds.indexOf(record.scenario) * 4 +
        (record.runtime === 'bun' ? 2 : 0) +
        (record.library === 'rentnerpdf-wasm' ? 1 : 0)
    )
}

function requireGate(record: RunRecord): void {
    const gate = record.gate
    if (
        record.error ||
        record.unsupported ||
        gate?.passed !== true ||
        !Array.isArray(gate.checks) ||
        !gate.checks.some((check) => check.required) ||
        gate.checks.some((check) => check.required && check.status !== 'passed')
    ) {
        throw new Error(
            `Incomplete measurement or correctness checks for ${recordKey(record)}: ${record.error ?? record.unsupported ?? 'gate did not pass'}`,
        )
    }
}

function releaseResults(result: BenchmarkResults): BenchmarkResults {
    const records = result.records
        .filter(({ library }) => releaseEngine(library))
        .toSorted((a, b) => rank(a) - rank(b))
    const libraries = result.libraries
        .filter(({ id }) => releaseEngine(id))
        .toSorted((a, b) => a.id.localeCompare(b.id))
    if (records.length === 0)
        throw new Error('No RentnerPDF measurements to publish')
    const env = result.environment
    if (typeof env.quick !== 'boolean' || env.quick)
        throw new Error('Release benchmarks require full measurements')
    if (!env.commit || !/^[a-f\d]{40}$/.test(env.commit)) {
        throw new Error(
            'Release benchmarks require the full measured commit SHA',
        )
    }
    const ids = new Set(libraries.map(({ id }) => id))
    if (ids.size !== libraries.length)
        throw new Error('Duplicate RentnerPDF library metadata')
    if (new Set(libraries.map(stableVersion)).size !== 1) {
        throw new Error('Expected one RentnerPDF version per result')
    }
    for (const record of records) {
        const { scenario, runtime, library } = record
        const context = recordKey(record)
        if (
            !isScenarioId(scenario) ||
            !releaseRuntimes.some((id) => id === runtime) ||
            !env.runtimes[runtime] ||
            !ids.has(library)
        ) {
            throw new Error(`Missing or invalid workload metadata: ${context}`)
        }
        requireGate(record)
    }
    return { environment: env, libraries, records }
}

function runnerSettings({ environment: env }: BenchmarkResults) {
    return [
        env.os,
        env.arch,
        env.cpu,
        env.cores,
        env.availableCores ?? env.cores,
        env.memoryBytes,
        env.runtimes.node,
        env.runtimes.bun,
        env.ci?.runUrl,
        env.ci?.attempt,
        env.ci?.image,
        env.ci?.runner,
        env.ci?.job,
    ]
}

function releaseIdentity(result: BenchmarkResults) {
    const library = result.libraries[0]
    const commit = result.environment.commit
    if (library === undefined || !commit)
        throw new Error('Missing release identity')
    return { version: stableVersion(library), commit }
}

function referenceResults(
    result: BenchmarkResults,
    candidate: BenchmarkResults,
): BenchmarkResults {
    if (
        result.environment.quick !== candidate.environment.quick ||
        result.environment.commit !== candidate.environment.commit ||
        JSON.stringify(runnerSettings(result)) !==
            JSON.stringify(runnerSettings(candidate))
    ) {
        throw new Error(
            'Reference benchmarks must use the candidate commit, runner and runtime versions',
        )
    }
    if (result.libraries.length !== referenceIds.length)
        throw new Error(
            'Expected only pdfmake and React-PDF reference metadata',
        )
    const libraries = referenceIds.map((id) => {
        const entry = result.libraries.find((lib) => lib.id === id)
        const packageName = id === 'pdfmake' ? 'pdfmake' : '@react-pdf/renderer'
        if (
            entry?.packageName !== packageName ||
            entry.version !== manifest.dependencies[packageName]
        ) {
            throw new Error(
                `Expected the benchmark manifest version for ${packageName}`,
            )
        }
        return entry
    })
    const supported = candidate.records.filter(
        (row) =>
            row.library === 'rentnerpdf' &&
            row.runtime === 'node' &&
            focusAreas.some(([id]) => id === row.scenario),
    )
    const expected = new Set(
        supported.flatMap(({ scenario }) =>
            referenceIds.map((id) => `${scenario}/node/${id}`),
        ),
    )
    if (!expected.size)
        throw new Error(
            'Reference files belong to a group with headline measurements',
        )
    for (const row of result.records) {
        const key = recordKey(row)
        if (!expected.delete(key))
            throw new Error(`Unexpected or duplicate reference record: ${key}`)
        if (
            row.scenario === 's12' &&
            row.unsupported &&
            !row.error &&
            !row.gate &&
            !row.warm &&
            !row.cold &&
            !row.mass &&
            !row.concurrency &&
            !row.server
        )
            continue
        requireGate(row)
        focusValue(row)
        if (
            row.scenario === 's8' &&
            row.mass?.some((point) => point.parallelism !== 'workers')
        ) {
            throw new Error(`Expected a worker pool for ${key}`)
        }
        if (
            row.scenario === 's13' &&
            (row.server?.server !== 'node:http' ||
                row.server.concurrency !==
                    supported.find(({ scenario }) => scenario === 's13')?.server
                        ?.concurrency)
        ) {
            throw new Error(`Expected the same HTTP server workload for ${key}`)
        }
    }
    if (expected.size)
        throw new Error(`Missing reference record: ${[...expected].join(', ')}`)
    return {
        environment: result.environment,
        libraries,
        records: result.records,
    }
}

function withoutRounds({ rounds: _rounds, ...record }: RunRecord): RunRecord {
    return record
}

export function compareReleases(
    inputs: readonly ReleaseBenchmarkGroup[],
    mode: 'paired' | 'published' = 'paired',
) {
    const groups = inputs
        .map(({ baseline, candidate, comparison }): ReleaseBenchmarkGroup => {
            const current = releaseResults(candidate)
            return {
                baseline: releaseResults(baseline),
                candidate: current,
                ...(comparison
                    ? { comparison: referenceResults(comparison, current) }
                    : {}),
            }
        })
        .toSorted(
            (a, b) =>
                rank(a.baseline.records[0]!) - rank(b.baseline.records[0]!),
        )
    const first = groups[0]
    if (first === undefined)
        throw new Error('At least one release benchmark pair is required')
    const baseline = releaseIdentity(first.baseline)
    const candidate = releaseIdentity(first.candidate)
    const baselineRunUrl = first.baseline.environment.ci?.runUrl
    const runUrl = first.candidate.environment.ci?.runUrl
    if (
        baseline.commit === candidate.commit ||
        Bun.semver.order(baseline.version, candidate.version) >= 0
    ) {
        throw new Error(
            'The candidate must be a newer release measured at a different commit',
        )
    }
    if (
        mode === 'published' &&
        (!baselineRunUrl || !runUrl || baselineRunUrl === runUrl)
    ) {
        throw new Error(
            'Expected separate published baseline and candidate runs',
        )
    }
    const seen = new Set<string>()
    const records = groups
        .flatMap((group) => {
            for (const [result, expected, expectedRun] of [
                [group.baseline, baseline, baselineRunUrl],
                [group.candidate, candidate, runUrl],
            ] as const) {
                const identity = releaseIdentity(result)
                if (
                    identity.version !== expected.version ||
                    identity.commit !== expected.commit ||
                    result.environment.ci?.runUrl !== expectedRun
                ) {
                    throw new Error(
                        'The benchmark groups must identify the same two releases, commits and their runs',
                    )
                }
            }
            if (
                mode === 'paired' &&
                JSON.stringify(runnerSettings(group.baseline)) !==
                    JSON.stringify(runnerSettings(group.candidate))
            ) {
                throw new Error(
                    'The baseline and candidate must use the same runner and runtime versions in each pair',
                )
            }
            const pairs = pairByKey(
                {
                    baseline: group.baseline.records,
                    candidate: group.candidate.records,
                },
                recordKey,
                'benchmark record',
            )
            for (const pair of pairs) {
                const key = recordKey(pair.baseline)
                if (seen.has(key))
                    throw new Error(
                        `Duplicate benchmark record across groups: ${key}`,
                    )
                seen.add(key)
                if (mode === 'paired') pairedRounds(pair)
            }
            // Rounds pair two releases of one run. Those of separate runs do
            // not belong together, so only the raw groups keep them.
            return mode === 'paired'
                ? pairs
                : pairs.map(({ baseline: before, candidate: after }) => ({
                      baseline: withoutRounds(before),
                      candidate: withoutRounds(after),
                  }))
        })
        .toSorted((a, b) => rank(a.baseline) - rank(b.baseline))
    for (const scenario of new Set(
        records.map((pair) => pair.baseline.scenario),
    )) {
        for (const runtime of releaseRuntimes) {
            for (const engine of releaseEngines) {
                const key = `${scenario}/${runtime}/${engine}`
                if (!seen.has(key))
                    throw new Error(`Missing release benchmark record: ${key}`)
            }
        }
    }
    const referenceLibraries =
        groups.find((group) => group.comparison)?.comparison?.libraries ?? []
    return {
        mode,
        baseline,
        candidate,
        baselineRunUrl,
        runUrl,
        records,
        groups,
        referenceLibraries,
    }
}

export function comparePublishedReleases(
    published: unknown,
    candidates: readonly BenchmarkResults[],
) {
    if (!Array.isArray(published))
        throw new Error('Expected the previous release benchmark archive')
    const previous: ReleaseBenchmarkGroup[] = []
    const baseline = published.map((group: unknown) => {
        if (!isRecord(group) || !isBenchmarkResults(group.candidate))
            throw new Error('Missing published RentnerPDF measurements')
        // A release archive can also supply the preceding release's column.
        // Keep it out of the new raw pair so archives never grow recursively.
        if (
            isBenchmarkResults(group.baseline) &&
            group.baseline.environment.ci?.runUrl &&
            group.baseline.environment.ci.runUrl !==
                group.candidate.environment.ci?.runUrl
        ) {
            previous.push({
                baseline: group.baseline,
                candidate: group.candidate,
            })
        }
        return group.candidate
    })
    for (const result of candidates) {
        if (
            result.libraries.some(({ id }) => !releaseEngine(id)) ||
            result.records.some(({ library }) => !releaseEngine(library))
        ) {
            throw new Error('Release candidates must measure only RentnerPDF')
        }
    }
    const groups = pairByKey(
        { baseline, candidate: candidates },
        ({ records }) =>
            records
                .filter(({ library }) => releaseEngine(library))
                .map(recordKey)
                .toSorted()
                .join(','),
        'published benchmark group',
    )
    const comparison = compareReleases(groups, 'published')
    if (previous.length !== baseline.length) return comparison
    const history = compareReleases(previous, 'published')
    return {
        ...comparison,
        history: {
            version: history.baseline.version,
            records: history.records.map((pair) => pair.baseline),
        },
    }
}

export type ReleaseComparison = ReturnType<typeof compareReleases> & {
    readonly history?: { version: string; records: readonly RunRecord[] }
}
