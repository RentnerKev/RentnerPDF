import { loadBackend } from '../bindings/load.ts'
import type { BackendId } from '../bindings/Types/binding.types.ts'
import { candidates } from '../encoders/candidates.ts'
import { scenarios } from '../generators/scenarios.ts'
import {
    argument,
    collectGarbage,
    raisePriority,
    runtime,
    summarize,
} from './runtime.ts'
import type { PairedResult } from './Types/bench.types.ts'

/**
 * Paired end-to-end benchmark (build + encode + cross + decode). Each trial
 * runs every candidate once in a rotating order with a full GC before each
 * run (not timed), so slow drift of a shared or throttling machine affects
 * all candidates alike. Prints one `RESULT <json>` line.
 */

const minTrials = 15
const maxTrials = 300
const budgetMs = 12_000

raisePriority()
const backend = await loadBackend(argument('backend') as BackendId)
const selected = candidates.filter(
    (candidate) => backend.id === 'native' || !candidate.nativeOnly,
)
const results: PairedResult[] = []

for (const scenario of scenarios) {
    const build = scenario.prepare()
    const run = (index: number): number => {
        const candidate = selected[index]!
        collectGarbage()
        const start = performance.now()
        let sum = 0
        for (const document of build())
            sum += candidate.decode(backend.binding, candidate.encode(document))
        const elapsed = performance.now() - start
        if (!Number.isFinite(sum)) throw new Error('Invalid checksum')
        return elapsed
    }
    for (let warmup = 0; warmup < 3; warmup++)
        selected.forEach((_, index) => run(index))

    const times: number[][] = selected.map(() => [])
    const started = performance.now()
    let trial = 0
    while (
        trial < minTrials ||
        (trial < maxTrials && performance.now() - started < budgetMs)
    ) {
        for (let step = 0; step < selected.length; step++) {
            const index = (trial + step) % selected.length
            times[index]!.push(run(index))
        }
        trial++
    }

    const json = times[0]!
    for (const [index, candidate] of selected.entries()) {
        const own = times[index]!
        const ratios = own
            .map((time, at) => time / json[at]!)
            .toSorted((a, b) => a - b)
        const quantile = (fraction: number): number =>
            ratios[
                Math.min(
                    ratios.length - 1,
                    Math.floor(fraction * ratios.length),
                )
            ]!
        results.push({
            runtime,
            backend: backend.id,
            candidate: candidate.id,
            scenario: scenario.id,
            ...summarize(own.map((time) => time * 1e6)),
            ratio: summarize(ratios).median,
            ratioP25: quantile(0.25),
            ratioP75: quantile(0.75),
        })
    }
    console.error(`${runtime} ${backend.id} ${scenario.id}: ${trial} trials`)
}

console.log(`RESULT ${JSON.stringify(results)}`)
