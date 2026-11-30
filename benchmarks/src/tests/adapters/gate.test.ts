import { describe, expect, test } from 'bun:test'
import { libraries, libraryIds } from '../../adapters/index.ts'
import { loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import { scenarioIds, scenarios } from '../../scenarios/index.ts'

// Guards the adapters against library updates (Dependabot): every adapter must
// keep producing output that passes the correctness gate.
describe.each(libraryIds)('%s adapter', (id) => {
    test.each(scenarioIds)(
        'passes the gate for %s',
        async (scenarioId) => {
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
