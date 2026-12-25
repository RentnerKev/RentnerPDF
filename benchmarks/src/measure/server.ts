// S13: an HTTP server that renders the S2 invoice on `/invoice` and answers
// `/health` at once: `node:http` on Node.js, `Bun.serve` on Bun. It prints
// `READY <port>`; the orchestrator drives the load, brackets the measurement
// with `/__bench/start` and `/__bench/stop` (which returns the server's
// `ServerMeasurement`) and then stops the process.
import { createServer } from 'node:http'
import { isServerJob, parseJob } from '../lib/jobs.ts'
import { invoiceScenario } from '../scenarios/invoice.ts'
import { eventLoopMonitor } from './event-loop.ts'
import { runMain, setupRenderer } from './setup.ts'

interface Reply {
    readonly status: number
    readonly type: string
    /** Render results are backed by an `ArrayBuffer`, never a shared one. */
    readonly body: Uint8Array<ArrayBuffer> | string
}

function text(status: number, body: string): Reply {
    return {
        status,
        type: 'text/plain; charset=utf-8',
        body,
    }
}

async function main(): Promise<void> {
    const job = parseJob(process.argv.slice(2), isServerJob)
    const { renderer } = await setupRenderer(job.library)
    await renderer.render(invoiceScenario)
    const server = typeof Bun === 'undefined' ? 'node:http' : 'Bun.serve'
    const monitor = eventLoopMonitor(server)

    async function handle(path: string): Promise<Reply> {
        switch (path) {
            case '/health':
                return text(200, 'ok')
            case '/invoice':
                return {
                    status: 200,
                    type: 'application/pdf',
                    body: (await renderer.render(
                        invoiceScenario,
                    )) as Uint8Array<ArrayBuffer>,
                }
            case '/__bench/start':
                monitor.reset()
                return text(200, 'started')
            case '/__bench/stop':
                return {
                    status: 200,
                    type: 'application/json',
                    body: JSON.stringify(monitor.result()),
                }
            default:
                return text(404, 'not found')
        }
    }
    async function safely(path: string): Promise<Reply> {
        try {
            return await handle(path)
        } catch (error) {
            process.stderr.write(`${String(error)}\n`)
            return text(500, String(error))
        }
    }

    if (typeof Bun !== 'undefined') {
        const listener = Bun.serve({
            hostname: '127.0.0.1',
            port: 0,
            fetch: async (request) => {
                const reply = await safely(new URL(request.url).pathname)
                return new Response(reply.body, {
                    status: reply.status,
                    headers: { 'content-type': reply.type },
                })
            },
        })
        process.stdout.write(`READY ${listener.port}\n`)
        return
    }
    const listener = createServer((request, response) => {
        async function respond(): Promise<void> {
            const reply = await safely(request.url ?? '/')
            response.writeHead(reply.status, { 'content-type': reply.type })
            response.end(reply.body)
        }
        void respond()
    })
    listener.listen(0, '127.0.0.1', () => {
        const address = listener.address()
        const port = typeof address === 'object' && address ? address.port : 0
        process.stdout.write(`READY ${port}\n`)
    })
}

await runMain(main)
