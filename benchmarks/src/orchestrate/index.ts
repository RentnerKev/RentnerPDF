import { libraries, unsupportedReason } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import type { RunArgs } from '../lib/run-args.ts'
import type { RunRecord, Runtime } from '../measure/Types/result.types.ts'
import { isDocumentScenarioId } from '../scenarios/index.ts'
import { loadScenarios } from '../scenarios/load.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'
import { measureConcurrency } from './concurrency.ts'
import { measureDocument } from './document.ts'
import { measureMass } from './mass.ts'
import { measureServer } from './server.ts'

/** One record per library, scenario and runtime; nothing overlaps. */
export const measureRecord = async (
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
    if (isDocumentScenarioId(scenario)) {
        return measureDocument(library, scenario, runtime, args)
    }
    switch (loadScenarios[scenario].kind) {
        case 'mass':
            return measureMass(library, runtime, args)
        case 'concurrency':
            return measureConcurrency(library, runtime, args)
        case 'server':
            return measureServer(library, runtime, args)
    }
}
