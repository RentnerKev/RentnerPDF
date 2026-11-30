import { describe, expect, test } from 'bun:test'
import { percentile, summarize } from '../../lib/stats.ts'

describe('percentile', () => {
    test('interpolates between neighbours', () => {
        expect(percentile([1, 2, 3, 4], 0.5)).toBe(2.5)
        expect(percentile([10, 20], 0.95)).toBeCloseTo(19.5)
    })

    test('returns NaN for no samples', () => {
        expect(percentile([], 0.5)).toBeNaN()
    })
})

describe('summarize', () => {
    test('sorts input and reports spread', () => {
        const summary = summarize([5, 1, 3])
        expect(summary.samples).toBe(3)
        expect(summary.medianMs).toBe(3)
        expect(summary.minMs).toBe(1)
        expect(summary.maxMs).toBe(5)
        expect(summary.meanMs).toBe(3)
        expect(summary.ci95Ms).toBeCloseTo((1.96 * 2) / Math.sqrt(3))
    })

    test('a single sample has no confidence interval', () => {
        expect(summarize([7]).ci95Ms).toBe(0)
    })
})
