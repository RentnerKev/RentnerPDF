import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { LibraryId } from '../adapters/Types/adapter.ts'
import { startServerChild } from '../lib/child-process.ts'
import { runGate } from '../lib/gate.ts'
import { jobArgv } from '../lib/jobs.ts'
import { healthProbe, invoiceLoad } from '../lib/load-client.ts'
import { isServerMeasurement } from '../lib/results.ts'
import type { RunArgs } from '../lib/run-args.ts'
import { latencySummary } from '../lib/stats.ts'
import type { RunRecord, Runtime } from '../measure/Types/result.ts'
import { invoiceScenario } from '../scenarios/invoice.ts'
import { serverScenario } from '../scenarios/load.ts'
import { childScripts, harnessRoot, outDir } from './paths.ts'

const control = async (base: string, path: string): Promise<unknown> => {
    const response = await fetch(`${base}${path}`)
    if (!response.ok) throw new Error(`${path}: HTTP ${response.status}`)
    return path.endsWith('/stop') ? response.json() : response.text()
}

/**
 * S13: starts the server child, warms it up, then measures `durationMs` of
 * `/invoice` load with the `/health` probe running alongside.
 */
export const measureServer = async (
    library: LibraryId,
    runtime: Runtime,
    args: RunArgs,
): Promise<RunRecord> => {
    const base = { library, scenario: serverScenario.id, runtime }
    const plan = args.quick ? serverScenario.quick : serverScenario.full
    const child = startServerChild(
        runtime,
        childScripts.server,
        jobArgv({ library }),
        harnessRoot,
    )
    try {
        const url = `http://127.0.0.1:${await child.ready}`
        await invoiceLoad(url, plan.concurrency, plan.warmupMs)
        await control(url, '/__bench/start')
        let loading = true
        const probe = healthProbe(url, plan.probeIntervalMs, () => loading)
        const load = await invoiceLoad(url, plan.concurrency, plan.durationMs)
        loading = false
        const health = await probe
        const measured = await control(url, '/__bench/stop')
        if (!isServerMeasurement(measured)) {
            return { ...base, error: 'malformed server measurement' }
        }
        if (load.failures > 0 || load.first === undefined) {
            return {
                ...base,
                error: `${load.failures} of ${load.failures + load.pdfs} invoice requests failed; ${child.stderr().trim().split(/\r?\n/).slice(-2).join(' ')}`,
            }
        }
        const out = join(outDir, `${library}-s13-${runtime}.pdf`)
        await writeFile(out, load.first)
        return {
            ...base,
            server: {
                ...measured,
                concurrency: plan.concurrency,
                durationMs: load.wallMs,
                pdfs: load.pdfs,
                pdfsPerSecond: load.pdfs / (load.wallMs / 1000),
                invoiceLatency: latencySummary(load.latencies),
                health: latencySummary(health),
            },
            gate: await runGate(load.first, out, invoiceScenario),
        }
    } catch (error) {
        const detail = child.stderr().trim().split(/\r?\n/).slice(-2).join(' ')
        return {
            ...base,
            error: `${error instanceof Error ? error.message : String(error)}${detail ? `; ${detail}` : ''}`,
        }
    } finally {
        await child.stop()
    }
}
