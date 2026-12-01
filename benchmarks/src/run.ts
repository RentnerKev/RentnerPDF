// Benchmark orchestrator: one fresh process per library, scenario and runtime
// (fairness rule 5 in docs/planning/06-performance.md).
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { libraries, unsupportedReason } from './adapters/index.ts'
import type { LibraryId } from './adapters/Types/adapter.ts'
import { childArgv } from './lib/child-args.ts'
import { runChild } from './lib/child-process.ts'
import { environment, runtimeVersions } from './lib/environment.ts'
import { runGate } from './lib/gate.ts'
import { installSize } from './lib/install-size.ts'
import { markdownReport } from './lib/report.ts'
import { isWarmResult, resultLine } from './lib/results.ts'
import { parseRunArgs, type RunArgs, usage } from './lib/run-args.ts'
import { summarize } from './lib/stats.ts'
import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
    Runtime,
    TimeSummary,
} from './measure/Types/result.ts'
import { scenarios } from './scenarios/index.ts'
import type { ScenarioId } from './scenarios/Types/scenario.ts'

const root = fileURLToPath(new URL('..', import.meta.url))
const childScript = fileURLToPath(
    new URL('./measure/child.ts', import.meta.url),
)
const resultsDir = join(root, 'results')

const recordStatus = (record: RunRecord): string => {
    if (record.unsupported) return `not supported: ${record.unsupported}\n`
    if (record.error) return `error: ${record.error}\n`
    return 'done\n'
}

const failure = (stderr: string, code: number | null): string =>
    stderr.trim().split(/\r?\n/).slice(-3).join(' ') || `exit code ${code}`

const coldStart = async (
    runtime: Runtime,
    args: string[],
    runs: number,
    timeoutMs: number | undefined,
): Promise<TimeSummary> => {
    // One discarded run warms the OS file cache, as hyperfine's --warmup does.
    const durations: number[] = []
    for (let index = 0; index <= runs; index += 1) {
        // oxlint-disable-next-line no-await-in-loop -- cold starts are timed one process at a time
        const outcome = await runChild(
            runtime,
            childScript,
            args,
            root,
            timeoutMs,
        )
        if (outcome.code !== 0)
            throw new Error(failure(outcome.stderr, outcome.code))
        if (index > 0) durations.push(outcome.wallMs)
    }
    return summarize(durations)
}

const measureOne = async (
    library: LibraryId,
    scenario: ScenarioId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> => {
    const base = { library, scenario, runtime }
    const unsupported = unsupportedReason(library, scenario)
    if (unsupported) return { ...base, unsupported }
    const unavailable = libraries[library].unavailable?.()
    if (unavailable) return { ...base, error: unavailable }
    const out = join(resultsDir, 'out', `${library}-${scenario}-${runtime}.pdf`)
    const { sampling } = scenarios[scenario]
    // A render of a large document takes minutes in the slowest library.
    const timeoutMs = sampling === undefined ? undefined : 3_600_000
    const warmOutcome = await runChild(
        runtime,
        childScript,
        childArgv({ library, scenario, mode: 'warm', quick: args.quick, out }),
        root,
        timeoutMs,
    )
    if (warmOutcome.code !== 0) {
        return { ...base, error: failure(warmOutcome.stderr, warmOutcome.code) }
    }
    const warm = resultLine(warmOutcome.stdout)
    if (!isWarmResult(warm)) return { ...base, error: 'malformed child result' }
    const gate = await runGate(
        new Uint8Array(await readFile(out)),
        out,
        scenarios[scenario],
    )
    const coldRuns =
        sampling === undefined
            ? args.coldRuns
            : args.quick
              ? 0
              : Math.min(args.coldRuns, sampling.coldRuns)
    if (coldRuns === 0) return { ...base, warm, gate }
    try {
        const cold = await coldStart(
            runtime,
            childArgv({ library, scenario, mode: 'once', quick: args.quick }),
            coldRuns,
            timeoutMs,
        )
        return { ...base, warm, gate, cold }
    } catch (error) {
        return { ...base, warm, gate, error: `cold start: ${String(error)}` }
    }
}

const main = async (): Promise<void> => {
    if (process.argv.includes('--help')) {
        process.stdout.write(usage)
        return
    }
    const versions = runtimeVersions()
    const available = (['bun', 'node'] as const).filter(
        (runtime) => versions[runtime] !== undefined,
    )
    const args = parseRunArgs(process.argv.slice(2), available)
    const missing = args.runtimes.filter((runtime) => !versions[runtime])
    if (missing.length > 0)
        throw new Error(`not on PATH: ${missing.join(', ')}`)
    await mkdir(join(resultsDir, 'out'), { recursive: true })

    const libraryInfo: LibraryInfo[] = await Promise.all(
        args.libraries.map(async (id) => {
            const library = libraries[id]
            const { packageName } = library
            const size = library.installSize
                ? await library.installSize()
                : await installSize(root, packageName)
            return {
                id,
                packageName,
                version: size.version,
                installBytes: size.bytes,
                installPackages: size.packages,
            }
        }),
    )

    const records: RunRecord[] = []
    // Inputs such as the S5 images are written once, before any process
    // is measured.
    for (const scenario of args.scenarios) {
        // oxlint-disable-next-line no-await-in-loop -- one scenario at a time keeps the output ordered
        await scenarios[scenario].prepare?.()
    }
    for (const scenario of args.scenarios) {
        for (const library of args.libraries) {
            for (const runtime of args.runtimes) {
                process.stdout.write(`${scenario} ${library} ${runtime} … `)
                // oxlint-disable-next-line no-await-in-loop -- measurements must never overlap
                const record = await measureOne(
                    library,
                    scenario,
                    runtime,
                    args,
                )
                records.push(record)
                process.stdout.write(recordStatus(record))
            }
        }
    }

    const results: BenchmarkResults = {
        environment: environment(versions, args.quick),
        libraries: libraryInfo,
        records,
    }
    const stamp = results.environment.date.replaceAll(/[:.]/g, '-')
    const file = args.out ?? join(resultsDir, `${stamp}.json`)
    const json = `${JSON.stringify(results, null, 2)}\n`
    await writeFile(file, json)
    await writeFile(join(resultsDir, 'latest.json'), json)
    const report = markdownReport(results)
    await writeFile(join(resultsDir, 'report.md'), report)
    process.stdout.write(`\n${report}\nResults: ${file}\n`)
    if (
        records.some(
            (record) =>
                record.error || (!record.unsupported && !record.gate?.passed),
        )
    ) {
        process.exitCode = 1
    }
}

await main()
