import { mkdir, readFile, rm } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { runChild, stderrTail } from '../lib/child-process.ts'
import { isBenchmarkResults } from '../lib/results.ts'
import type { BenchmarkResults } from '../measure/Types/result.types.ts'
import { harnessRoot, resultsDir } from '../orchestrate/paths.ts'
import { binarySize, harnessRuns, isMeasured, metricValue } from './metrics.ts'
import type { Budget, BudgetPlatform } from './Types/budget.types.ts'

const runScript = fileURLToPath(new URL('../run.ts', import.meta.url))
export const budgetResultsDir = join(resultsDir, 'budgets')

const log = (line: string): void => {
    process.stdout.write(`${line}\n`)
}

/**
 * Measures every budget that has a limit on `platform`, or none on any
 * platform because it still needs its first baseline: binary sizes once,
 * the harness runs `repeats` times (each repeat runs every scenario once,
 * so repeats interleave). Returns the values per budget id.
 */
export const measureBudgets = async (
    budgets: readonly Budget[],
    platform: BudgetPlatform,
    repeats: number,
): Promise<Record<string, number[]>> => {
    const active = budgets.filter((budget) => isMeasured(budget, platform))
    const samples: Record<string, number[]> = {}
    for (const budget of active) {
        if (budget.metric.kind !== 'binary-size') continue
        // eslint-disable-next-line no-await-in-loop -- small files, read in order
        samples[budget.id] = [await binarySize(budget.metric)]
    }
    await mkdir(budgetResultsDir, { recursive: true })
    const runs = harnessRuns(active)
    for (let repeat = 1; repeat <= repeats; repeat += 1) {
        const results: BenchmarkResults[] = []
        for (const run of runs) {
            const out = join(
                budgetResultsDir,
                `${repeat}-${run.scenario}-${run.runtime}.json`,
            )
            const batch = run.scenario === 's8'
            const libraries =
                batch && repeat % 2 === 0
                    ? run.libraries.toReversed()
                    : run.libraries
            log(
                `repeat ${repeat}/${repeats}: ${run.scenario} ${run.runtime} ${libraries.join(',')}`,
            )
            // eslint-disable-next-line no-await-in-loop -- clear last run's result before reusing its path
            await rm(out, { force: true })
            // eslint-disable-next-line no-await-in-loop -- measurements must never overlap
            const outcome = await runChild(
                'bun',
                runScript,
                [
                    '--scenario',
                    run.scenario,
                    '--library',
                    libraries.join(','),
                    '--runtime',
                    run.runtime,
                    '--cold-runs',
                    '0',
                    ...(batch ? ['--s8-reference'] : []),
                    '--out',
                    out,
                ],
                harnessRoot,
                3_600_000,
            )
            try {
                // eslint-disable-next-line no-await-in-loop -- see above
                const parsed: unknown = JSON.parse(await readFile(out, 'utf8'))
                if (isBenchmarkResults(parsed)) results.push(parsed)
            } catch {
                log(
                    `  no results (exit ${outcome.code}): ${stderrTail(outcome.stderr, 2)}`,
                )
            }
        }
        for (const budget of active) {
            if (budget.metric.kind === 'binary-size') continue
            const value = metricValue(results, budget.metric)
            if (value === undefined) continue
            samples[budget.id] = [...(samples[budget.id] ?? []), value]
        }
    }
    return samples
}
