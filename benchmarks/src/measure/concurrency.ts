// S9: keeps N `render()` calls of the S2 invoice in flight in one process
// and prints a `ConcurrencyPoint` as the last stdout line.
import { writeFile } from 'node:fs/promises'
import { isConcurrencyJob, parseJob } from '../lib/jobs.ts'
import { latencySummary } from '../lib/stats.ts'
import { invoiceScenario } from '../scenarios/invoice.ts'
import { maxRssBytes, printResult, runMain, setupRenderer } from './setup.ts'
import type { ConcurrencyPoint } from './Types/result.types.ts'

const main = async (): Promise<void> => {
    const job = parseJob(process.argv.slice(2), isConcurrencyJob)
    const { renderer } = await setupRenderer(job.library)
    for (let index = 0; index < job.warmup; index += 1) {
        // eslint-disable-next-line no-await-in-loop -- the warm-up is sequential
        await renderer.render(invoiceScenario)
    }
    const latencies: number[] = []
    let first: Uint8Array | undefined
    let started = 0
    const lane = async (): Promise<void> => {
        while (started < job.renders) {
            started += 1
            const start = performance.now()
            // eslint-disable-next-line no-await-in-loop -- each lane keeps one render in flight
            const bytes = await renderer.render(invoiceScenario)
            latencies.push(performance.now() - start)
            first ??= bytes
        }
    }
    const start = performance.now()
    await Promise.all(Array.from({ length: job.concurrency }, lane))
    const wallMs = performance.now() - start
    if (first === undefined) throw new Error('no render finished')
    await writeFile(job.out, first)
    const point: ConcurrencyPoint = {
        concurrency: job.concurrency,
        documents: latencies.length,
        wallMs,
        docsPerSecond: latencies.length / (wallMs / 1000),
        latency: latencySummary(latencies),
        maxRssBytes: maxRssBytes(),
    }
    printResult(point)
}

await runMain(main)
