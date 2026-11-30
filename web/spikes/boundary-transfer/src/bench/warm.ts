import { do_not_optimize, measure } from 'mitata'

import { loadBackend } from '../bindings/load.ts'
import type { BackendId } from '../bindings/Types/binding.types.ts'
import { candidateById } from '../encoders/candidates.ts'
import { scenarioById, scenarios } from '../generators/scenarios.ts'
import {
    argument,
    collectGarbage,
    raisePriority,
    runtime,
    summarize,
} from './runtime.ts'
import type { Phase, WarmResult } from './Types/bench.types.ts'

/**
 * Warm benchmarks for one backend and one candidate in one process, so JIT
 * and GC state of other candidates cannot interfere. Prints one
 * `RESULT <json>` line.
 */

raisePriority()
const backendId = argument('backend') as BackendId
const candidate = candidateById(argument('candidate'))
const only = process.argv.includes('--scenario')
    ? [scenarioById(argument('scenario'))]
    : scenarios
const backend = await loadBackend(backendId)
const binding = backend.binding
const results: WarmResult[] = []

const options = {
    gc: collectGarbage,
    min_samples: 20,
    min_cpu_time: 1_000_000_000,
}

for (const scenario of only) {
    const build = scenario.prepare()
    const documents = build()
    const payloads = documents.map((document) =>
        candidate.detach(candidate.encode(document)),
    )
    const phases: Record<Phase, () => unknown> = {
        build: () => build(),
        encode: () => {
            let last: unknown
            for (const document of documents) last = candidate.encode(document)
            return last
        },
        cross: () => {
            let sum = 0
            for (const payload of payloads)
                sum += candidate.cross(binding, payload)
            return sum
        },
        decode: () => {
            let sum = 0
            for (const payload of payloads)
                sum += candidate.decode(binding, payload)
            return sum
        },
        e2e: () => {
            let sum = 0
            for (const document of build())
                sum += candidate.decode(binding, candidate.encode(document))
            return sum
        },
    }
    for (const [phase, run] of Object.entries(phases) as [
        Phase,
        () => unknown,
    ][]) {
        // Benchmarks must run one after another, never concurrently.
        // oxlint-disable-next-line no-await-in-loop
        const stats = await measure(() => do_not_optimize(run()), options)
        const timing = summarize(stats.samples)
        results.push({
            runtime,
            backend: backend.id,
            candidate: candidate.id,
            scenario: scenario.id,
            phase,
            ...timing,
        })
        console.error(
            `${runtime} ${backend.id} ${candidate.id} ${scenario.id} ${phase}: ${(timing.median / 1e6).toFixed(3)} ms`,
        )
    }
}

console.log(`RESULT ${JSON.stringify(results)}`)
