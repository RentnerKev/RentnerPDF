// The playground's render engine: one worker, reused for every render and
// replaced once it has failed.
import { expect, test } from 'bun:test'
import { playgroundRenderer } from '../../../playground/src/lib/document/engine.ts'
import type { RenderInput } from '../../index.ts'
import { type ServedWorker, servedWorker } from '../worker/fakes.ts'

const input: RenderInput = { pages: [{ children: [] }] }

test('a render worker that fails after it is ready is replaced', async () => {
    const workers: ServedWorker[] = []
    const descriptor = Object.getOwnPropertyDescriptor(globalThis, 'Worker')
    Object.defineProperty(globalThis, 'Worker', {
        configurable: true,
        value: function PlaygroundWorker() {
            const worker = servedWorker()
            workers.push(worker)
            return worker.port
        },
    })
    try {
        const first = await playgroundRenderer.renderDetailed(input)
        expect(first.pageCount).toBe(1)
        expect(
            (await playgroundRenderer.renderDetailed(input)).pageCount,
        ).toBe(1)
        expect(workers).toHaveLength(1)

        // A message the page cannot read closes the connection for good.
        workers[0]?.port.dispatchEvent(new Event('messageerror'))
        const next = await playgroundRenderer.renderDetailed(input)
        expect(next.pageCount).toBe(1)
        expect(workers).toHaveLength(2)
    } finally {
        // The failed worker's engine is dropped, so later tests get their own.
        workers.at(-1)?.port.dispatchEvent(new Event('error'))
        if (descriptor === undefined) Reflect.deleteProperty(globalThis, 'Worker')
        else Object.defineProperty(globalThis, 'Worker', descriptor)
        for (const worker of workers) worker.close()
    }
})
