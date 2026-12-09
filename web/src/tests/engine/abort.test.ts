// A render's deadline: its signal aborts with the outer signal or once
// timeoutMs has passed, also beyond the longest delay of setTimeout.
import { afterEach, describe, expect, jest, test } from 'bun:test'
import { deadline } from '../../engine/abort.ts'

afterEach(() => {
    jest.useRealTimers()
})

describe('deadline', () => {
    test('a timeout beyond the range of setTimeout does not fire at once', async () => {
        const limit = deadline(undefined, 3_000_000_000)
        await new Promise((resolve) => setTimeout(resolve, 20))
        expect(limit?.signal.aborted).toBe(false)
        limit?.clear()
    })

    test('a timeout beyond the range of setTimeout fires once it has passed', () => {
        jest.useFakeTimers()
        const limit = deadline(undefined, 3_000_000_000)
        jest.advanceTimersByTime(2_999_999_999)
        expect(limit?.signal.aborted).toBe(false)
        jest.advanceTimersByTime(1)
        expect(limit?.signal.reason).toMatchObject({
            code: 'ABORTED',
            message:
                'the render did not finish within 3000000000 ms (timeoutMs)',
        })
    })
})
