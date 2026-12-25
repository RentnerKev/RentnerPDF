// Repeats the native S8 batch of 10,000 invoices or the S13 server of two
// releases in turns and adds the rounds to their result files.
import { mkdir, rm, writeFile } from 'node:fs/promises'
import { join, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { runChild, stderrTail } from './lib/child-process.ts'
import {
    isPairedScenario,
    type PairedScenario,
    roundOf,
    roundOrder,
    withRounds,
} from './lib/pair-rounds.ts'
import { readBenchmarkResults } from './lib/results.ts'
import type { PairRound, Runtime } from './measure/Types/result.types.ts'
import { harnessRoot, resultsDir } from './orchestrate/paths.ts'

const usage = `Usage: bun run pairs --baseline <directory> --results <directory> --scenario <s8|s13> [--rounds 8]

--baseline is the benchmarks/ directory of the baseline release with this
harness; the candidate is this checkout. --results contains baseline.json
and candidate.json with the full run of the scenario on this machine.
`
const runtimes: readonly Runtime[] = ['bun', 'node']
type Variant = 'baseline' | 'candidate'

async function measureRound(
    harness: string,
    scenario: PairedScenario,
    runtime: Runtime,
    name: string,
    commit: string | null,
    first: boolean,
): Promise<PairRound> {
    const out = join(resultsDir, 'pairs', `${name}.json`)
    // A run that fails early must not leave the file of an earlier one.
    await rm(out, { force: true })
    const outcome = await runChild(
        'bun',
        join(harness, 'src/run.ts'),
        [
            '--scenario',
            scenario,
            '--runtime',
            runtime,
            '--library',
            'rentnerpdf',
            '--out',
            out,
            ...(scenario === 's8' ? ['--s8-large'] : []),
        ],
        harness,
    )
    try {
        return roundOf(await readBenchmarkResults(out), commit, first)
    } catch (error) {
        throw new Error(
            `${name} failed: ${stderrTail(outcome.stderr, 3) || String(error)}`,
            { cause: error },
        )
    }
}

function speed({ mass, server }: PairRound): string {
    return (mass?.docsPerSecond ?? server?.pdfsPerSecond ?? Number.NaN).toFixed(
        1,
    )
}

async function main(): Promise<void> {
    const { values } = parseArgs({
        options: {
            help: { type: 'boolean' },
            baseline: { type: 'string' },
            results: { type: 'string' },
            scenario: { type: 'string' },
            rounds: { type: 'string', default: '8' },
        },
    })
    if (values.help) {
        process.stdout.write(usage)
        return
    }
    const { scenario } = values
    const count = Number(values.rounds)
    if (
        values.baseline === undefined ||
        values.results === undefined ||
        !isPairedScenario(scenario)
    )
        throw new Error(usage)
    if (!Number.isInteger(count) || count < 2 || count % 2 !== 0)
        throw new Error(
            '--rounds must be an even number, so each release runs first equally often',
        )
    const harness: Record<Variant, string> = {
        baseline: resolve(values.baseline),
        candidate: harnessRoot,
    }
    const files: Record<Variant, string> = {
        baseline: resolve(values.results, 'baseline.json'),
        candidate: resolve(values.results, 'candidate.json'),
    }
    const results = {
        baseline: await readBenchmarkResults(files.baseline),
        candidate: await readBenchmarkResults(files.candidate),
    }
    await mkdir(join(resultsDir, 'pairs'), { recursive: true })
    const rounds = {
        baseline: new Map<Runtime, PairRound[]>(),
        candidate: new Map<Runtime, PairRound[]>(),
    }
    for (let round = 0; round < count; round += 1) {
        for (const runtime of runtimes) {
            for (const [index, variant] of roundOrder(round).entries()) {
                // eslint-disable-next-line no-await-in-loop -- measurements must never overlap
                const measured = await measureRound(
                    harness[variant],
                    scenario,
                    runtime,
                    `${scenario}-${runtime}-${round + 1}-${variant}`,
                    results[variant].environment.commit,
                    index === 0,
                )
                const own = rounds[variant].get(runtime) ?? []
                rounds[variant].set(runtime, [...own, measured])
                process.stdout.write(
                    `${scenario} ${runtime} round ${round + 1}/${count} ${variant}: ${speed(measured)} PDFs/s\n`,
                )
            }
        }
    }
    await Promise.all(
        (['baseline', 'candidate'] as const).map(async (variant) =>
            writeFile(
                files[variant],
                `${JSON.stringify(withRounds(results[variant], scenario, rounds[variant]), null, 2)}\n`,
            ),
        ),
    )
}

await main()
