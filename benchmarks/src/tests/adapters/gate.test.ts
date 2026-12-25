import { describe, expect, test } from 'bun:test'
import { mkdtemp, readFile, rm } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    libraries,
    libraryIds,
    unsupportedReason,
} from '../../adapters/index.ts'
import type { LibraryId } from '../../adapters/Types/adapter.types.ts'
import { loadAssets } from '../../lib/assets.ts'
import { runGate } from '../../lib/gate.ts'
import { batchScenario } from '../../lib/invoice-batch.ts'
import { isMassPoint } from '../../lib/results.ts'
import { runJobPoint } from '../../orchestrate/job-point.ts'
import { childScripts } from '../../orchestrate/paths.ts'
import { documentScenarioIds, scenarios } from '../../scenarios/index.ts'
import type { DocumentScenarioId } from '../../scenarios/Types/scenario.types.ts'

/** Why a case cannot run here; reported as a skip, never as a pass. */
function skipReason(
    id: LibraryId,
    scenarioId: DocumentScenarioId,
): string | undefined {
    return unsupportedReason(id, scenarioId) ?? libraries[id].unavailable?.()
}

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

// The S8 e-invoices: an adapter that embeds Factur-X XML passes the gate with
// the XML checks on one invoice, and a plain invoice fails them. The smallest
// e-invoice batch runs through the S8 child, its pool and its samples.
describe.each(libraryIds.filter((id) => libraries[id].eInvoice === true))(
    '%s e-invoice',
    (id) => {
        const reason = libraries[id].unavailable?.()
        test.skipIf(reason !== undefined)(
            reason === undefined
                ? 'passes the gate with its embedded XML'
                : `passes the gate with its embedded XML (skipped: ${reason})`,
            async () => {
                const renderer = await (
                    await libraries[id].load()
                ).setup(await loadAssets())
                const scenario = batchScenario(0, true)
                const gate = await runGate(
                    await renderer.render(scenario),
                    '',
                    scenario,
                    id,
                )
                expect(
                    gate.checks.filter(
                        (entry) => entry.required && entry.status === 'failed',
                    ),
                ).toEqual([])
                expect(
                    gate.checks.find(
                        ({ name }) => name === 'e-invoice validation',
                    )?.status,
                ).toBe('passed')
                const plain = await runGate(
                    await renderer.render(batchScenario(0)),
                    '',
                    scenario,
                    id,
                )
                expect(
                    plain.checks.find(({ name }) => name === 'e-invoice XML')
                        ?.status,
                ).toBe('failed')
            },
            30_000,
        )
        test.skipIf(reason !== undefined)(
            'renders an S8 e-invoice batch in its child process',
            async () => {
                const directory = await mkdtemp(join(tmpdir(), 's8-e-invoice-'))
                try {
                    const outPrefix = join(directory, id)
                    const result = await runJobPoint(
                        'bun',
                        childScripts.mass,
                        {
                            library: id,
                            workers: 2,
                            documents: 2,
                            samples: [0, 1],
                            outPrefix,
                            eInvoice: true,
                        },
                        '2×2 e-invoice',
                        isMassPoint,
                    )
                    expect(result).toMatchObject({
                        point: { documents: 2, workers: 2, eInvoice: true },
                    })
                    const gates = await Promise.all(
                        [0, 1].map(async (index) => {
                            const path = `${outPrefix}-${index}.pdf`
                            const bytes = new Uint8Array(await readFile(path))
                            return runGate(
                                bytes,
                                path,
                                batchScenario(index, true),
                                id,
                            )
                        }),
                    )
                    for (const gate of gates) {
                        expect(
                            gate.checks
                                .filter(({ name }) =>
                                    name.startsWith('e-invoice'),
                                )
                                .map(({ status }) => status),
                        ).toEqual(['passed', 'passed'])
                    }
                } finally {
                    await rm(directory, { recursive: true, force: true })
                }
            },
            60_000,
        )
    },
)
