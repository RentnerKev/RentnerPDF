// A short S9-style check (06 – Performance): N parallel `render()` calls
// on one native engine. Every render returns the bytes of a sequential
// render, at most `threads` render at the same time while the others wait
// in the engine's queue, and the event loop stays responsive, because the
// engine's own threads do the work. The benchmark suite measures the real
// S9 numbers; this check guards the behavior.
import { describe, expect, test } from 'bun:test'
import { availableParallelism } from 'node:os'
import { createEngine } from '../../index.ts'
import { longDocument } from './batch-documents.ts'

const THREADS = 4

/** Samples the engine and the event loop every millisecond until stopped. */
const probe = (sample: () => void) => {
    let last = performance.now()
    let maxGapMs = 0
    const timer = setInterval(() => {
        const now = performance.now()
        maxGapMs = Math.max(maxGapMs, now - last)
        last = now
        sample()
    }, 1)
    return {
        stop: (): number => {
            clearInterval(timer)
            return maxGapMs
        },
    }
}

describe('S9-style concurrency', () => {
    test('parallel renders are correct, bounded by the threads and off the event loop', async () => {
        const engine = await createEngine({ threads: THREADS })
        const document = longDocument(1500)
        const sequentialStart = performance.now()
        const expected = await engine.render(document)
        const singleMs = performance.now() - sequentialStart

        for (const parallel of [1, 4, 16]) {
            let mostActive = 0
            let mostQueued = 0
            const loop = probe(() => {
                const stats = engine.stats()
                mostActive = Math.max(mostActive, stats.rendersActive)
                mostQueued = Math.max(mostQueued, stats.rendersQueued)
            })
            const start = performance.now()
            // oxlint-disable-next-line no-await-in-loop -- one level of parallelism at a time
            const pdfs = await Promise.all(
                Array.from({ length: parallel }, () => engine.render(document)),
            )
            const wallMs = performance.now() - start
            const maxGapMs = loop.stop()
            for (const pdf of pdfs) {
                expect(Buffer.compare(pdf, expected)).toBe(0)
            }
            expect(mostActive).toBeLessThanOrEqual(THREADS)
            if (parallel > THREADS) expect(mostQueued).toBeGreaterThan(0)
            // Encoding the documents runs on the event loop; rendering does not.
            expect(maxGapMs).toBeLessThan(Math.max(100, singleMs / 2))
            if (parallel === 16 && availableParallelism() >= THREADS) {
                // Sixteen renders on four threads take far less than
                // sixteen sequential ones.
                expect(wallMs).toBeLessThan(parallel * singleMs * 0.75)
            }
        }
        expect(engine.stats()).toMatchObject({
            rendersActive: 0,
            rendersQueued: 0,
        })
    })
})
