// The status line's figures round before they pick their unit.
import { describe, expect, test } from 'bun:test'
import { formatBytes, formatDuration } from '../../../lib/document/format.ts'

describe('formatBytes', () => {
    test('shows bytes, KiB and MiB', () => {
        expect(formatBytes(812)).toBe('812 B')
        expect(formatBytes(42_189)).toBe('41.2 KiB')
        expect(formatBytes(1_048_500)).toBe('1023.9 KiB')
        expect(formatBytes(1_363_149)).toBe('1.3 MiB')
    })

    test('a size that rounds to 1024 KiB is shown in MiB', () => {
        expect(formatBytes(1_048_525)).toBe('1.0 MiB')
        expect(formatBytes(1_048_575)).toBe('1.0 MiB')
    })
})

describe('formatDuration', () => {
    test('shows milliseconds below a second, else seconds', () => {
        expect(formatDuration(84.4)).toBe('84 ms')
        expect(formatDuration(999.4)).toBe('999 ms')
        expect(formatDuration(1250)).toBe('1.25 s')
    })

    test('a duration that rounds to 1000 ms is shown in seconds', () => {
        expect(formatDuration(999.5)).toBe('1.00 s')
        expect(formatDuration(999.9)).toBe('1.00 s')
    })
})
