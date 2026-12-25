// The playground's render engine: one worker, reused for every render and
// replaced once it has failed. A render ends with its edit or its preview.
import { expect, test } from 'bun:test'
import { bindSource, playgroundRenderer } from '../../../lib/document/engine.ts'
import type { RenderInput } from '../../../../../src/index.ts'
import {
    type ServedWorker,
    servedWorker,
} from '../../../../../src/tests/worker/fakes.ts'

const input: RenderInput = { pages: [{ children: [] }] }

test('the edit and the preview cancel a render without AbortSignal.any', async () => {
    const any = Object.getOwnPropertyDescriptor(AbortSignal, 'any')
    Reflect.deleteProperty(AbortSignal, 'any')
    try {
        expect('any' in AbortSignal).toBe(false)
        function render(edit: AbortController, preview: AbortController) {
            return playgroundRenderer.renderDetailed(
                bindSource(input, edit.signal),
                {
                    signal: preview.signal,
                },
            )
        }
        const edited = new AbortController()
        edited.abort(new Error('edited'))
        await expect(render(edited, new AbortController())).rejects.toThrow(
            'edited',
        )
        const replaced = new AbortController()
        replaced.abort(new Error('replaced'))
        await expect(render(new AbortController(), replaced)).rejects.toThrow(
            'replaced',
        )
    } finally {
        if (any !== undefined) Object.defineProperty(AbortSignal, 'any', any)
    }
})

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
        expect((await playgroundRenderer.renderDetailed(input)).pageCount).toBe(
            1,
        )
        expect(workers).toHaveLength(1)

        // A message the page cannot read closes the connection for good.
        workers[0]?.port.dispatchEvent(new Event('messageerror'))
        const next = await playgroundRenderer.renderDetailed(input)
        expect(next.pageCount).toBe(1)
        expect(workers).toHaveLength(2)
    } finally {
        // The failed worker's engine is dropped, so later tests get their own.
        workers.at(-1)?.port.dispatchEvent(new Event('error'))
        if (descriptor === undefined)
            Reflect.deleteProperty(globalThis, 'Worker')
        else Object.defineProperty(globalThis, 'Worker', descriptor)
        for (const worker of workers) worker.close()
    }
})
