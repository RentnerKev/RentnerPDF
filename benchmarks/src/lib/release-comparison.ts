import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from '../measure/Types/result.ts'
import { isScenarioId, scenarioIds } from '../scenarios/index.ts'

export interface Pair<T> {
    readonly baseline: T
    readonly candidate: T
}

export const releaseEngines = ['rentnerpdf', 'rentnerpdf-wasm'] as const
export const releaseRuntimes = ['node', 'bun'] as const

const releaseEngine = (id: string): boolean =>
    releaseEngines.some((engine) => engine === id)

const recordKey = ({ scenario, runtime, library }: RunRecord): string =>
    `${scenario}/${runtime}/${library}`

/** Matches identical workloads even when the two runs wrote them in a different order. */
export function pairByKey<T>(
    { baseline, candidate }: Pair<readonly T[]>,
    key: (value: T) => string,
    context: string,
): Pair<T>[] {
    const index = (items: readonly T[], side: string) => {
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

const stableVersion = (library: LibraryInfo): string => {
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

const rank = (record: RunRecord): number =>
    scenarioIds.indexOf(record.scenario) * 4 +
    (record.runtime === 'bun' ? 2 : 0) +
    (record.library === 'rentnerpdf-wasm' ? 1 : 0)

const releaseResults = (result: BenchmarkResults): BenchmarkResults => {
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
        const { scenario, runtime, library, gate } = record
        const context = recordKey(record)
        if (
            !isScenarioId(scenario) ||
            !releaseRuntimes.some((id) => id === runtime) ||
            !env.runtimes[runtime] ||
            !ids.has(library)
        ) {
            throw new Error(`Missing or invalid workload metadata: ${context}`)
        }
        if (
            record.error ||
            record.unsupported ||
            gate?.passed !== true ||
            !Array.isArray(gate.checks) ||
            !gate.checks.some((check) => check.required) ||
            gate.checks.some(
                (check) => check.required && check.status !== 'passed',
            )
        ) {
            throw new Error(
                `Incomplete measurement or correctness checks for ${context}: ${record.error ?? record.unsupported ?? 'gate did not pass'}`,
            )
        }
    }
    return { environment: env, libraries, records }
}

const runnerSettings = ({ environment: env }: BenchmarkResults) => [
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

const releaseIdentity = (result: BenchmarkResults) => {
    const library = result.libraries[0]
    const commit = result.environment.commit
    if (library === undefined || !commit)
        throw new Error('Missing release identity')
    return { version: stableVersion(library), commit }
}

export function compareReleases(inputs: readonly Pair<BenchmarkResults>[]) {
    const groups = inputs
        .map(({ baseline, candidate }) => ({
            baseline: releaseResults(baseline),
            candidate: releaseResults(candidate),
        }))
        .toSorted(
            (a, b) =>
                rank(a.baseline.records[0]!) - rank(b.baseline.records[0]!),
        )
    const first = groups[0]
    if (first === undefined)
        throw new Error('At least one release benchmark pair is required')
    const baseline = releaseIdentity(first.baseline)
    const candidate = releaseIdentity(first.candidate)
    const runUrl = first.candidate.environment.ci?.runUrl
    if (
        baseline.commit === candidate.commit ||
        Bun.semver.order(baseline.version, candidate.version) >= 0
    ) {
        throw new Error(
            'The candidate must be a newer release measured at a different commit',
        )
    }
    const seen = new Set<string>()
    const records = groups
        .flatMap((group) => {
            for (const [result, expected] of [
                [group.baseline, baseline],
                [group.candidate, candidate],
            ] as const) {
                const identity = releaseIdentity(result)
                if (
                    identity.version !== expected.version ||
                    identity.commit !== expected.commit ||
                    result.environment.ci?.runUrl !== runUrl
                ) {
                    throw new Error(
                        'The benchmark groups must identify the same two releases, commits and run',
                    )
                }
            }
            if (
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
            }
            return pairs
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
    return { baseline, candidate, runUrl, records, groups }
}

export type ReleaseComparison = ReturnType<typeof compareReleases>
