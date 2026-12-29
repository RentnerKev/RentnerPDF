// The engine that `usePdf()` and `<PdfPreview document>` share without
// `engine`: one worker for the page, and another one once that is of no use.
import { afterEach, beforeEach, expect, test } from 'bun:test'
import { settle } from '../settle.ts'
import { replaceWorker } from './fake-worker.ts'

let fake: ReturnType<typeof replaceWorker>
beforeEach(() => {
    fake = replaceWorker()
})
afterEach(() => fake.restore())

let copies = 0
/** A page of its own: the module keeps the engine of the page. */
async function newPage() {
    return (await import(
        `../../worker/shared-engine.ts?copy=${++copies}`
    )) as typeof import('../../worker/shared-engine.ts')
}

test('all renders of a page share one engine', async () => {
    const { sharedWorkerEngine } = await newPage()
    expect(fake.started).toEqual([])
    const first = sharedWorkerEngine()
    const second = sharedWorkerEngine()
    expect(fake.started).toHaveLength(1)
    fake.started[0]?.ready()
    expect(await first).toBe(await second)
    expect(await sharedWorkerEngine()).toBe(await first)
    expect(fake.started).toHaveLength(1)
})

test('a failed start is tried again by the next render', async () => {
    const { sharedWorkerEngine } = await newPage()
    const failing = [sharedWorkerEngine(), sharedWorkerEngine()].map(settle)
    fake.started[0]?.dispatch('error', { type: 'error' })
    for (const outcome of await Promise.all(failing))
        expect(outcome).toBeInstanceOf(Error)
    expect(fake.started[0]?.terminated).toBe(true)

    const engine = sharedWorkerEngine()
    expect(fake.started).toHaveLength(2)
    fake.started[1]?.ready()
    expect((await engine).version).toBe('9.8.7-fake')
})

test('a worker that breaks is replaced', async () => {
    const { sharedWorkerEngine } = await newPage()
    const opening = sharedWorkerEngine()
    fake.started[0]?.ready()
    const broken = await opening
    fake.started[0]?.fail('out of memory')
    const next = sharedWorkerEngine()
    expect(fake.started).toHaveLength(2)
    fake.started[1]?.ready()
    expect(await next).not.toBe(broken)
    // The broken one is closed, and later errors of it change nothing.
    expect(fake.started[0]?.terminated).toBe(true)
    fake.started[0]?.fail('again')
    expect(await sharedWorkerEngine()).toBe(await next)
})
