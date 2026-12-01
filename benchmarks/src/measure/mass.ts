// S8: renders one batch of distinct invoices in a fresh process and prints
// a `MassPoint` as the last stdout line. Libraries with `parallelism:
// 'workers'` render in a `worker_threads` pool (fairness rule 4), the
// native engine with concurrent `render()` calls on one engine.
import { writeFile } from 'node:fs/promises'
import { Worker } from 'node:worker_threads'
import { libraries } from '../adapters/index.ts'
import { batchScenario, looksLikePdf } from '../lib/invoice-batch.ts'
import { isMassJob, parseJob } from '../lib/jobs.ts'
import {
    cpuMsSince,
    maxRssBytes,
    printResult,
    runMain,
    setupRenderer,
} from './setup.ts'
import type { MassJob, MassWorkerData, MassWorkerMessage } from './Types/job.ts'
import type { MassPoint } from './Types/result.ts'

interface BatchOutcome {
    readonly wallMs: number
    readonly cpuMs: number
    readonly readyRssBytes: number
    readonly rendered: number
    readonly invalid: number
    readonly samples: ReadonlyMap<number, Uint8Array>
}

/** Concurrent `render()` calls on one engine, `workers` in flight at once. */
const asyncBatch = async (job: MassJob): Promise<BatchOutcome> => {
    const { renderer } = await setupRenderer(job.library)
    // Warm-up, as in every pool worker.
    await renderer.render(batchScenario(0))
    const wanted = new Set(job.samples)
    const samples = new Map<number, Uint8Array>()
    let next = 0
    let rendered = 0
    let invalid = 0
    const lane = async (): Promise<void> => {
        for (;;) {
            const index = next
            next += 1
            if (index >= job.documents) return
            // oxlint-disable-next-line no-await-in-loop -- each lane renders one document at a time
            const bytes = await renderer.render(batchScenario(index))
            rendered += 1
            if (!looksLikePdf(bytes)) invalid += 1
            if (wanted.has(index)) samples.set(index, bytes)
        }
    }
    const readyRssBytes = process.memoryUsage().rss
    const cpu = process.cpuUsage()
    const start = performance.now()
    await Promise.all(Array.from({ length: job.workers }, lane))
    const wallMs = performance.now() - start
    return {
        wallMs,
        cpuMs: cpuMsSince(cpu),
        readyRssBytes,
        rendered,
        invalid,
        samples,
    }
}

const workerScript = new URL('./mass-worker.ts', import.meta.url)

/** A `worker_threads` pool; workers take batch indices from a shared counter. */
const poolBatch = async (job: MassJob): Promise<BatchOutcome> => {
    const data: MassWorkerData = {
        library: job.library,
        documents: job.documents,
        samples: job.samples,
        counter: new SharedArrayBuffer(4),
    }
    const workers = Array.from(
        { length: job.workers },
        () => new Worker(workerScript, { workerData: data }),
    )
    const samples = new Map<number, Uint8Array>()
    let rendered = 0
    let invalid = 0
    let ready = 0
    let done = 0
    let start = 0
    let cpu: NodeJS.CpuUsage = { user: 0, system: 0 }
    let readyRssBytes = 0
    try {
        return await new Promise<BatchOutcome>((resolve, reject) => {
            const onMessage = (message: MassWorkerMessage): void => {
                if (message.type === 'ready') {
                    ready += 1
                    if (ready < workers.length) return
                    // Every engine is set up and warm: the batch starts.
                    readyRssBytes = process.memoryUsage().rss
                    cpu = process.cpuUsage()
                    start = performance.now()
                    for (const worker of workers) {
                        // oxlint-disable-next-line unicorn/require-post-message-target-origin -- a worker_threads port, not a window
                        worker.postMessage('start')
                    }
                } else if (message.type === 'sample') {
                    samples.set(message.index, message.bytes)
                } else {
                    rendered += message.rendered
                    invalid += message.invalid
                    done += 1
                    if (done < workers.length) return
                    resolve({
                        wallMs: performance.now() - start,
                        cpuMs: cpuMsSince(cpu),
                        readyRssBytes,
                        rendered,
                        invalid,
                        samples,
                    })
                }
            }
            for (const worker of workers) {
                worker.on('message', onMessage)
                worker.once('error', reject)
            }
        })
    } finally {
        await Promise.all(workers.map(async (worker) => worker.terminate()))
    }
}

const main = async (): Promise<void> => {
    const job = parseJob(process.argv.slice(2), isMassJob)
    const parallelism = libraries[job.library].parallelism ?? 'workers'
    const outcome =
        parallelism === 'async' ? await asyncBatch(job) : await poolBatch(job)
    if (outcome.rendered !== job.documents) {
        throw new Error(
            `rendered ${outcome.rendered} of ${job.documents} documents`,
        )
    }
    if (outcome.invalid > 0) {
        throw new Error(`${outcome.invalid} outputs are not complete PDFs`)
    }
    await Promise.all(
        job.samples.map(async (index) => {
            const bytes = outcome.samples.get(index)
            if (bytes === undefined) throw new Error(`sample ${index} missing`)
            await writeFile(`${job.outPrefix}-${index}.pdf`, bytes)
        }),
    )
    const point: MassPoint = {
        workers: job.workers,
        parallelism,
        documents: job.documents,
        wallMs: outcome.wallMs,
        docsPerSecond: job.documents / (outcome.wallMs / 1000),
        cpuMsPerDocument: outcome.cpuMs / job.documents,
        maxRssBytes: maxRssBytes(),
        readyRssBytes: outcome.readyRssBytes,
    }
    printResult(point)
}

await runMain(main)
