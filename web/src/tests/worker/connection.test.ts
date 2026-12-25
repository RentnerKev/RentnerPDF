// The page's side of the worker protocol: one request in the worker at a
// time, in call order; aborted requests that wait are never posted, and the
// answer to an aborted request in the worker is dropped.
import { describe, expect, mock, test } from 'bun:test'
import { RentnerPdfError } from '../../engine/errors.ts'
import { connectWorker } from '../../worker/connection.ts'
import { WORKER_PROTOCOL } from '../../worker/protocol.ts'
import type { WorkerRequestFactory } from '../../worker/Types/connection.types.ts'
import { recordingPort } from './fakes.ts'

function render(): ReturnType<WorkerRequestFactory> {
    return [
        {
            type: 'render',
            detailed: false,
            document: { ir: new Uint8Array(), assets: [] },
        },
        [],
    ]
}

function answer(id: number, text: string) {
    return {
        protocol: WORKER_PROTOCOL,
        type: 'rendered',
        id,
        pdf: new TextEncoder().encode(text),
    }
}

async function settle(promise: Promise<unknown>): Promise<unknown> {
    return promise.then(
        (value) => ({ value }),
        (error: unknown) => ({ error }),
    )
}

function tick(): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve))
}

describe('worker connection', () => {
    test('posts one request at a time, in call order', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const first = connection.request(render)
        const second = connection.request(render)
        expect(port.posted.map((message) => message.id)).toEqual([1])
        port.deliver(answer(1, 'one'))
        expect(port.posted.map((message) => message.id)).toEqual([1, 2])
        port.deliver(answer(2, 'two'))
        expect(await first).toMatchObject({ type: 'rendered' })
        expect(await second).toMatchObject({ type: 'rendered' })
        expect(port.posted[0]).toMatchObject({
            protocol: WORKER_PROTOCOL,
            type: 'render',
        })
    })

    test('ignores messages of other protocols and unknown ids', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const request = settle(connection.request(render))
        port.deliver({ type: 'rendered', id: 1 })
        port.deliver(answer(7, 'other'))
        port.deliver('hello')
        await tick()
        port.deliver(answer(1, 'mine'))
        expect(await request).toMatchObject({ value: { type: 'rendered' } })
    })

    test('a malformed failure answer rejects and the queue goes on', async () => {
        // A failure without an error object threw inside the listener and
        // left every later request waiting (Phase 7 review).
        const port = recordingPort()
        const connection = connectWorker(port)
        const first = settle(connection.request(render))
        const second = connection.request(render)
        port.deliver({ protocol: WORKER_PROTOCOL, type: 'failed', id: 1 })
        expect(await first).toMatchObject({
            error: {
                message: 'the render worker reported an unreadable error',
            },
        })
        expect(port.posted.map((message) => message.id)).toEqual([1, 2])
        port.deliver(answer(2, 'two'))
        expect(await second).toMatchObject({ type: 'rendered' })
    })

    test('a waiting request whose signal aborts is never posted', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const controller = new AbortController()
        const first = connection.request(render)
        const build = mock(render)
        const stale = settle(connection.request(build, controller.signal))
        const third = connection.request(render)
        const reason = new Error('newer input')
        controller.abort(reason)
        const outcome = await stale
        expect(outcome).toMatchObject({ error: { code: 'ABORTED' } })
        expect((outcome as { error: RentnerPdfError }).error.cause).toBe(reason)
        port.deliver(answer(1, 'one'))
        await first
        expect(port.posted.map((message) => message.id)).toEqual([1, 3])
        expect(build).not.toHaveBeenCalled()
        port.deliver(answer(3, 'three'))
        await third
    })

    test('a failed request build rejects with its error and advances the queue', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const first = connection.request(render)
        const error = new Error('could not encode the request')
        const failed = settle(
            connection.request(() => {
                throw error
            }),
        )
        const next = connection.request(render)
        port.deliver(answer(1, 'one'))
        expect(await failed).toEqual({ error })
        expect(port.posted.map((message) => message.id)).toEqual([1, 3])
        port.deliver(answer(3, 'three'))
        await Promise.all([first, next])
    })

    test('an aborted request in the worker rejects at once; its answer is dropped', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const controller = new AbortController()
        const running = settle(connection.request(render, controller.signal))
        const next = connection.request(render)
        controller.abort()
        expect(await running).toMatchObject({ error: { code: 'ABORTED' } })
        // The worker is still busy: the next request waits for its answer.
        expect(port.posted).toHaveLength(1)
        port.deliver(answer(1, 'late'))
        expect(port.posted.map((message) => message.id)).toEqual([1, 2])
        port.deliver(answer(2, 'next'))
        expect(await next).toMatchObject({ type: 'rendered' })
    })

    test('an already aborted signal rejects without posting', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const outcome = await settle(
            connection.request(render, AbortSignal.abort()),
        )
        expect(outcome).toMatchObject({ error: { code: 'ABORTED' } })
        expect(port.posted).toHaveLength(0)
    })

    test('a failed answer rejects with the rebuilt error', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const request = settle(connection.request(render))
        port.deliver({
            protocol: WORKER_PROTOCOL,
            type: 'failed',
            id: 1,
            error: { name: 'TypeError', message: 'bad input' },
        })
        const { error } = (await request) as { error: Error }
        expect(error).toBeInstanceOf(Error)
        expect(error.name).toBe('TypeError')
        expect(error.message).toBe('bad input')
    })

    test('a failing worker rejects every request, also later ones', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const first = settle(connection.request(render))
        const second = settle(connection.request(render))
        port.fail('Uncaught SyntaxError in pdf.worker.js')
        for (const outcome of [await first, await second]) {
            expect((outcome as { error: Error }).error.message).toContain(
                'Uncaught SyntaxError in pdf.worker.js',
            )
        }
        const later = await settle(connection.request(render))
        expect(later).toHaveProperty('error')
        expect(port.posted).toHaveLength(1)
    })

    test('marks a worker error as handled; the requests report it', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const pending = settle(connection.request(render))
        let prevented = 0
        port.dispatch('error', {
            message: 'worker setup failed',
            preventDefault: () => {
                prevented += 1
            },
        })
        expect(prevented).toBe(1)
        expect(((await pending) as { error: Error }).error.message).toContain(
            'worker setup failed',
        )
    })

    test('close rejects pending requests with its reason', async () => {
        const port = recordingPort()
        const connection = connectWorker(port)
        const pending = settle(connection.request(render))
        const reason = new RentnerPdfError('ABORTED', 'terminated')
        connection.close(reason)
        expect(await pending).toEqual({ error: reason })
        expect(await settle(connection.request(render))).toEqual({
            error: reason,
        })
    })
})
