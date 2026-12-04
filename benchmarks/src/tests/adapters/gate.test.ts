import { describe, expect, test } from 'bun:test'
import {
    libraries,
    libraryIds,
    unsupportedReason,
} from '../../adapters/index.ts'
import type { LibraryId } from '../../adapters/Types/adapter.ts'
import { loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import { documentScenarioIds, scenarios } from '../../scenarios/index.ts'
import type { DocumentScenarioId } from '../../scenarios/Types/scenario.ts'

/** Why a case cannot run here; reported as a skip, never as a pass. */
const skipReason = (
    id: LibraryId,
    scenarioId: DocumentScenarioId,
): string | undefined =>
    unsupportedReason(id, scenarioId) ?? libraries[id].unavailable?.()

// S11 is the S3 report at 50 times the length: S3 covers the adapters, and
// the 5,000 pages take minutes in the slower libraries. The quick CI run
// renders S11 with RentnerPDF through the gate.
const gatedScenarios = documentScenarioIds.filter((id) => id !== 's11')

// Guards the adapters against library updates (Dependabot): every adapter must
// keep producing output that passes the correctness gate. RentnerPDF needs the
// local build (`bun run build`; CI builds it first) and skips scenarios it
// does not support yet.
describe.each(libraryIds)('%s adapter', (id) => {
    for (const scenarioId of gatedScenarios) {
        const reason = skipReason(id, scenarioId)
        const name =
            reason === undefined
                ? `passes the gate for ${scenarioId}`
                : `passes the gate for ${scenarioId} (skipped: ${reason})`
        test.skipIf(reason !== undefined)(
            name,
            async () => {
                const renderer = await (
                    await libraries[id].load()
                ).setup(await loadAssets(scenarioId))
                const scenario = scenarios[scenarioId]
                await scenario.prepare?.()
                const bytes = await renderer.render(scenario)
                const gate = await runGate(bytes, '', scenario, id)
                const failed = gate.checks.filter(
                    (entry) => entry.required && entry.status === 'failed',
                )
                expect(failed).toEqual([])
            },
            // React-PDF takes minutes for the large table documents.
            scenarios[scenarioId].sampling === undefined ? 30_000 : 900_000,
        )
    }
})
