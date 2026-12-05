import { readFileSync } from 'node:fs'
import { parentPort, Worker, workerData } from 'node:worker_threads'
import { nativeBinding } from '../../native/loader.ts'

const mode = workerData ?? process.argv[2]
const binding = nativeBinding()
const font = readFileSync(
    new URL('../../fonts/NotoSans-Regular.ttf', import.meta.url),
)
const document = Buffer.from('{"v":1,"pages":[{"children":[]}]}')

async function renderToExit(engine: InstanceType<typeof binding.NativeEngine>) {
    const pdf = await engine.render(document)
    if (pdf.toString('ascii', 0, 5) === '%PDF-') {
        process.exitCode = 0
        console.log('rendered')
    }
}

function create() {
    return new binding.NativeEngine([font], [], { threads: 2 })
}

if (mode === 'terminate') {
    const worker = new Worker(new URL(import.meta.url), { workerData: 'busy' })
    worker.once('message', async () => {
        await worker.terminate()
        console.log('terminated')
    })
} else if (mode === 'busy') {
    const engine = create()
    const pages = Array.from({ length: 60 }, () => ({
        children: [{ t: 'text', text: 'worker' }],
    }))
    const input = Buffer.from(JSON.stringify({ v: 1, pages }))
    void Promise.all(Array.from({ length: 12 }, () => engine.render(input)))
    parentPort?.postMessage('submitted', [])
} else {
    const engine = create()
    if (mode === 'idle') {
        console.log('idle')
    } else {
        // A pending Promise alone cannot keep a Node event loop alive. No
        // timer, worker port or explicit close should be needed here.
        process.exitCode = 2
        void renderToExit(engine)
    }
}
