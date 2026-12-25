// One worker of the S8 pool: sets up its own engine, renders one warm-up
// invoice, then takes batch indices from the shared counter until the batch
// is done. Started by measure/mass.ts, never imported.
import { type MessagePort, parentPort, workerData } from 'node:worker_threads'
import { batchScenario, looksLikePdf } from '../lib/invoice-batch.ts'
import { setupRenderer } from './setup.ts'
import type { MassWorkerData, MassWorkerMessage } from './Types/job.types.ts'

function workerPort(): MessagePort {
    if (parentPort === null)
        throw new Error('mass-worker.ts runs as a worker thread')
    return parentPort
}

const port = workerPort()
const data = workerData as MassWorkerData
const counter = new Int32Array(data.counter)
const wanted = new Set(data.samples)

function post(message: MassWorkerMessage): void {
    port.postMessage(message)
}

async function renderBatch(): Promise<void> {
    let rendered = 0
    let invalid = 0
    for (;;) {
        const index = Atomics.add(counter, 0, 1)
        if (index >= data.documents) break
        // eslint-disable-next-line no-await-in-loop -- a worker renders one document at a time
        const bytes = await renderer.render(batchScenario(index, data.eInvoice))
        rendered += 1
        if (!looksLikePdf(bytes)) invalid += 1
        if (wanted.has(index)) post({ type: 'sample', index, bytes })
    }
    post({ type: 'done', rendered, invalid })
}

const { renderer } = await setupRenderer(data.library)
await renderer.render(batchScenario(0, data.eInvoice))
port.once('message', () => {
    void renderBatch()
})
post({ type: 'ready' })
