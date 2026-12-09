import { describe, expect, test } from 'bun:test'
import { percentile, summarize, tQuantile975 } from '../../lib/stats.ts'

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
        // Three cold runs: t with 2 degrees of freedom, not the normal 1.96.
        expect(summary.ci95Ms).toBeCloseTo((4.3027 * 2) / Math.sqrt(3), 3)
    })

    test('a single sample has no confidence interval', () => {
        expect(summarize([7]).ci95Ms).toBe(0)
    })
})

describe('tQuantile975', () => {
    test('follows the t table and approaches the normal quantile', () => {
        expect(tQuantile975(1)).toBe(12.7062)
        expect(tQuantile975(9)).toBe(2.2622)
        expect(tQuantile975(30)).toBe(2.0423)
        expect(tQuantile975(31)).toBeCloseTo(2.0395, 4)
        expect(tQuantile975(60)).toBeCloseTo(2.0003, 4)
        expect(tQuantile975(120)).toBeCloseTo(1.9799, 4)
        expect(tQuantile975(100_000)).toBeCloseTo(1.96, 4)
    })
})
