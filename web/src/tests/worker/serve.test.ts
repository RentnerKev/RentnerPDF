// The worker's side of the protocol: one engine per worker, created by
// `init` (again after a failure), requests answered in arrival order, and
// messages of other protocols ignored.
import { afterEach, describe, expect, test } from 'bun:test'
import { engineError } from '../../engine/errors.ts'
import { WORKER_PROTOCOL } from '../../worker/protocol.ts'
import { serveWorker } from '../../worker/serve.ts'
import type { WorkerEngineInit } from '../../worker/Types/protocol.types.ts'
import { emptyLog, fakeBackend } from './fakes.ts'

const channels: MessageChannel[] = []

afterEach(() => {
    for (const channel of channels.splice(0)) {
        channel.port1.close()
        channel.port2.close()
    }
})

const init: WorkerEngineInit = {
    settings: {
        fonts: [],
        strict: false,
        imageCacheBytes: undefined,
    },
    defaultFont: false,
}

function renderRequest(id: number) {
    return {
        protocol: WORKER_PROTOCOL,
        type: 'render',
        id,
        detailed: false,
        document: { ir: new TextEncoder().encode('{"pages":[]}'), assets: [] },
    }
}

/** Serves a worker whose `init` fails as often as `failures` says. */
function serve(failures = 0) {
    const channel = new MessageChannel()
    channels.push(channel)
    const log = emptyLog()
    let opened = 0
    serveWorker(channel.port2, async () => {
        opened++
        if (opened <= failures) {
            throw engineError('UNSUPPORTED_FONT', 'broken')
        }
        return fakeBackend(log)
    })
    const answers: { id: number; type: string; error?: { message: string } }[] =
        []
    channel.port1.addEventListener('message', (event) => {
        answers.push(event.data)
    })
    channel.port1.start()
    function post(message: unknown) {
        channel.port1.postMessage(message)
    }
    async function settled(count: number) {
        while (answers.length < count) {
            // eslint-disable-next-line no-await-in-loop -- waits for answers
            await new Promise((resolve) => setTimeout(resolve, 1))
        }
        return answers
    }
    return { post, settled, log, opened: () => opened }
}

describe('serveWorker', () => {
    test('renders only after init and keeps its first engine', async () => {
        const worker = serve()
        worker.post(renderRequest(1))
        worker.post({ protocol: WORKER_PROTOCOL, type: 'init', id: 2, init })
        worker.post({ protocol: WORKER_PROTOCOL, type: 'init', id: 3, init })
        worker.post(renderRequest(4))
        const answers = await worker.settled(4)
        expect(answers.map(({ id, type }) => [id, type])).toEqual([
            [1, 'failed'],
            [2, 'ready'],
            [3, 'failed'],
            [4, 'rendered'],
        ])
        expect(answers[0]?.error?.message).toContain('no engine')
        expect(answers[2]?.error?.message).toContain('engine already')
        expect(worker.opened()).toBe(1)
        expect(worker.log.documents).toHaveLength(1)
    })

    test('a failed init can be repeated', async () => {
        const worker = serve(1)
        worker.post({ protocol: WORKER_PROTOCOL, type: 'init', id: 1, init })
        worker.post({ protocol: WORKER_PROTOCOL, type: 'init', id: 2, init })
        worker.post(renderRequest(3))
        const answers = await worker.settled(3)
        expect(answers.map(({ type }) => type)).toEqual([
            'failed',
            'ready',
            'rendered',
        ])
        expect(answers[0]?.error?.message).toBe('UNSUPPORTED_FONT: broken')
    })

    test('ignores messages of other protocols', async () => {
        const worker = serve()
        worker.post({ type: 'init', id: 1, init })
        worker.post({ protocol: 'other/1', type: 'init', id: 2, init })
        worker.post('hello')
        worker.post({ protocol: WORKER_PROTOCOL, type: 'init', id: 3, init })
        const answers = await worker.settled(1)
        await new Promise((resolve) => setTimeout(resolve, 10))
        expect(answers.map(({ id }) => id)).toEqual([3])
    })
})
