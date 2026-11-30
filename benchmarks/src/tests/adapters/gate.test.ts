import { describe, expect, test } from 'bun:test'
import {
    libraries,
    libraryIds,
    unsupportedReason,
} from '../../adapters/index.ts'
import { loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import { scenarioIds, scenarios } from '../../scenarios/index.ts'
import type { ScenarioId } from '../../scenarios/Types/scenario.ts'

// Guards the adapters against library updates (Dependabot): every adapter must
// keep producing output that passes the correctness gate. RentnerPDF needs the
// local build (`bun run build`) and skips scenarios it does not support yet.
describe.each(libraryIds)('%s adapter', (id) => {
    const runnable = (scenarioId: ScenarioId): boolean =>
        libraries[id].unavailable?.() === undefined &&
        unsupportedReason(id, scenarioId) === undefined
    test.each(scenarioIds)(
        'passes the gate for %s',
        async (scenarioId) => {
            if (!runnable(scenarioId)) return
            const renderer = await (
                await libraries[id].load()
            ).setup(await loadAssets())
            const scenario = scenarios[scenarioId]
            const bytes = await renderer.render(scenario)
            const gate = await runGate(bytes, '', scenario)
            const failed = gate.checks.filter(
                (entry) => entry.required && entry.status === 'failed',
            )
            expect(failed).toEqual([])
        },
        30_000,
    )
})
