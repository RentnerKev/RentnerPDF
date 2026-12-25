// Performance budgets (D-13): measures the budgets of benchmarks/budgets.json
// on this platform, compares them with their limits and exits with code 1
// when one fails without an accepted justification.
import { appendFile, mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { fileURLToPath } from 'node:url'
import {
    budgetsPassed,
    evaluateBudgets,
    inTier,
    firstBaselines,
    updateBaselines,
} from './budgets/evaluate.ts'
import { budgetResultsDir, measureBudgets } from './budgets/measure.ts'
import {
    currentPlatform,
    parseBaseBudgetFile,
    readBudgetFile,
} from './budgets/metrics.ts'
import { budgetSummary } from './budgets/summary.ts'
import type { Acceptance } from './budgets/Types/acceptance.types.ts'
import type {
    BudgetFile,
    BudgetPlatform,
    BudgetTier,
    Measurements,
} from './budgets/Types/budget.types.ts'
import { flag } from './lib/child-args.ts'
import { environment, runtimeVersions } from './lib/environment.ts'
import { isRecord } from './lib/record.ts'

const usage = `Usage: bun run bench:budgets [options]

  --tier <tier>        pull-request: the budgets checked on every pull
                       request; full (default): every budget
  --repeats <n>        harness repeats per budget (default: budgets.json)
  --budgets <file>     budget file (default: benchmarks/budgets.json)
  --base <file>        the base branch's budget file; looser budgets need
                       an accepted justification
  --acceptance <file>  accepted regressions (written by the CI job from the
                       PR label and body)
  --from <file>        evaluate stored measurements instead of measuring
  --out <file>         where measurements go (default:
                       results/budgets/measurements.json)
  --summary <file>     append the Markdown summary (GitHub step summary)
  --update             write the measured medians as this platform's
                       baselines into the budget file
`

const defaultBudgets = fileURLToPath(
    new URL('../budgets.json', import.meta.url),
)

function isTier(value: string): value is BudgetTier {
    return value === 'pull-request' || value === 'full'
}

function options(args: readonly string[]) {
    const repeats = flag(args, 'repeats')
    const tier = flag(args, 'tier') ?? 'full'
    if (!isTier(tier)) throw new Error('--tier must be pull-request or full')
    return {
        tier,
        repeats: repeats === undefined ? undefined : Number(repeats),
        budgets: flag(args, 'budgets') ?? defaultBudgets,
        base: flag(args, 'base'),
        acceptance: flag(args, 'acceptance'),
        from: flag(args, 'from'),
        out: flag(args, 'out') ?? join(budgetResultsDir, 'measurements.json'),
        summary: flag(args, 'summary'),
        update: args.includes('--update'),
    }
}

async function readJson(path: string): Promise<unknown> {
    return JSON.parse(await readFile(path, 'utf8'))
}

async function readAcceptance(path: string | undefined): Promise<Acceptance> {
    if (path === undefined) return { label: false, justifications: {} }
    const parsed = await readJson(path)
    if (
        !isRecord(parsed) ||
        typeof parsed.label !== 'boolean' ||
        !isRecord(parsed.justifications) ||
        !Object.values(parsed.justifications).every(
            (entry) => typeof entry === 'string',
        )
    ) {
        throw new Error(`invalid acceptance file: ${path}`)
    }
    return parsed as unknown as Acceptance
}

async function readBase(
    path: string | undefined,
): Promise<BudgetFile | undefined> {
    return path === undefined
        ? undefined
        : parseBaseBudgetFile(await readJson(path), path)
}

function isMeasurements(value: unknown): value is Measurements {
    return (
        isRecord(value) &&
        typeof value.platform === 'string' &&
        isRecord(value.samples) &&
        Object.values(value.samples).every(
            (entry) =>
                Array.isArray(entry) &&
                entry.every((sample) => typeof sample === 'number'),
        )
    )
}

async function main(): Promise<void> {
    const args = process.argv.slice(2)
    if (args.includes('--help')) {
        process.stdout.write(usage)
        return
    }
    const opts = options(args)
    const file = await readBudgetFile(opts.budgets)
    const repeats = opts.repeats ?? file.repeats
    if (!Number.isInteger(repeats) || repeats < 1) {
        throw new Error('--repeats must be a positive integer')
    }
    let measurements: Measurements
    if (opts.from === undefined) {
        const platform = currentPlatform()
        if (platform === undefined) {
            throw new Error(`no budgets for ${process.platform}`)
        }
        const env = environment(runtimeVersions(), false)
        measurements = {
            platform,
            date: env.date,
            commit: env.commit,
            samples: await measureBudgets(
                file.budgets.filter((budget) => inTier(budget, opts.tier)),
                platform,
                repeats,
            ),
        }
        await mkdir(dirname(opts.out), { recursive: true })
        await writeFile(opts.out, `${JSON.stringify(measurements, null, 2)}\n`)
    } else {
        const parsed = await readJson(opts.from)
        if (!isMeasurements(parsed)) {
            throw new Error(`not a measurements file: ${opts.from}`)
        }
        measurements = parsed
    }
    const platform = measurements.platform as BudgetPlatform
    const outcomes = evaluateBudgets({
        file,
        ...(await readBase(opts.base).then((base) =>
            base === undefined ? {} : { base },
        )),
        platform,
        samples: measurements.samples,
        acceptance: await readAcceptance(opts.acceptance),
        tier: opts.tier,
    })
    const summary = budgetSummary(outcomes, {
        platform,
        repeats,
        tier: opts.tier,
    })
    process.stdout.write(`\n${summary}`)
    if (opts.summary !== undefined) await appendFile(opts.summary, summary)
    if (opts.update) {
        const updated = updateBaselines(file, platform, measurements.samples)
        await writeFile(opts.budgets, `${JSON.stringify(updated, null, 4)}\n`)
        process.stdout.write(
            `Baselines for ${platform} written to ${opts.budgets}\n`,
        )
        for (const { id, baseline } of firstBaselines(
            file,
            measurements.samples,
        )) {
            process.stdout.write(
                `${id} has no limit yet and was not changed. Choose a tolerance and add to its platforms: "${platform}": { "baseline": ${baseline}, "tolerance": … }\n`,
            )
        }
        return
    }
    if (!budgetsPassed(outcomes)) process.exitCode = 1
}

await main()
