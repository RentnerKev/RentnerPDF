import { loadBackend } from '../bindings/load.ts'
import type { BackendId } from '../bindings/Types/binding.types.ts'
import { candidateById } from '../encoders/candidates.ts'
import { scenarioById } from '../generators/scenarios.ts'
import { argument, raisePriority, runtime } from './runtime.ts'
import type { ColdSample } from './Types/bench.types.ts'

/**
 * One cold run in a fresh process: binding load, then the first and second
 * end-to-end run (build + encode + decode). Prints one `RESULT <json>` line.
 */

raisePriority()
const backendId = argument('backend') as BackendId
const candidate = candidateById(argument('candidate'))
const scenario = scenarioById(argument('scenario'))

const loadStart = performance.now()
const { binding } = await loadBackend(backendId)
const loadMs = performance.now() - loadStart

const build = scenario.prepare()
const run = (): number => {
    const start = performance.now()
    let sum = 0
    for (const document of build())
        sum += candidate.decode(binding, candidate.encode(document))
    if (!Number.isFinite(sum)) throw new Error('Invalid checksum')
    return performance.now() - start
}
const firstMs = run()
const secondMs = run()

const sample: ColdSample = {
    runtime,
    backend: backendId,
    candidate: candidate.id,
    scenario: scenario.id,
    loadMs,
    firstMs,
    secondMs,
}
console.log(`RESULT ${JSON.stringify(sample)}`)
