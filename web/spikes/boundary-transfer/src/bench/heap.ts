import { loadBackend } from '../bindings/load.ts'
import type { BackendId } from '../bindings/Types/binding.types.ts'
import { candidateById } from '../encoders/candidates.ts'
import { scenarioById } from '../generators/scenarios.ts'
import { argument, collectGarbage, raisePriority, runtime } from './runtime.ts'
import type { HeapSample } from './Types/bench.types.ts'

/**
 * Memory in a fresh process: the live tree after construction (post-GC) and
 * the highest heapUsed + arrayBuffers while each document is encoded and
 * decoded (no forced GC in between, so uncollected garbage counts too).
 * Prints one `RESULT <json>` line.
 */

raisePriority()
const backendId = argument('backend') as BackendId
const candidate = candidateById(argument('candidate'))
const scenario = scenarioById(argument('scenario'))
const backend = await loadBackend(backendId)
const build = scenario.prepare()

// Warm the code paths once so lazily compiled code does not count.
for (const document of build())
    candidate.decode(backend.binding, candidate.encode(document))

const used = (): number => {
    const usage = process.memoryUsage()
    return usage.heapUsed + usage.arrayBuffers
}

collectGarbage()
const baseline = used()
const documents = build()
collectGarbage()
const tree = used() - baseline

let peak = tree
for (const document of documents) {
    const payload = candidate.encode(document)
    peak = Math.max(peak, used() - baseline)
    candidate.decode(backend.binding, payload)
    peak = Math.max(peak, used() - baseline)
}

const sample: HeapSample = {
    runtime,
    backend: backend.id,
    candidate: candidate.id,
    scenario: scenario.id,
    tree,
    peak,
    wasmMemory: backend.memoryBytes(),
}
console.log(`RESULT ${JSON.stringify(sample)}`)
