import { expect, test } from 'bun:test'
import { measure } from 'mitata'
import { samplingOptions } from '../../measure/setup.ts'

test('collects garbage before every warm sample, not once before the first', async () => {
    let collections = 0
    const stats = await measure(
        async () => {
            await Bun.sleep(1)
        },
        samplingOptions(
            () => {
                collections += 1
            },
            true,
            5,
        ),
    )
    expect(stats.samples.length).toBeGreaterThanOrEqual(5)
    expect(collections).toBeGreaterThanOrEqual(stats.samples.length)
})

test('keeps every warm sample, so p95, minimum and maximum cover all renders', async () => {
    const stats = await measure(
        async () => {
            await Bun.sleep(1)
        },
        { ...samplingOptions(() => {}, true, 20), min_cpu_time: 0 },
    )
    expect(stats.samples).toHaveLength(20)
})

test('measures without a GC when the runtime exposes none', () => {
    expect(samplingOptions(undefined, false)).toMatchObject({ gc: false })
})
