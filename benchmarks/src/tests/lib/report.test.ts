import { describe, expect, test } from 'bun:test'
import { markdownReport, unsupportedNotes } from '../../lib/report.ts'
import type { BenchmarkResults, RunRecord } from '../../measure/Types/result.ts'

const unsupported: RunRecord = {
    library: 'rentnerpdf',
    scenario: 's2',
    runtime: 'bun',
    unsupported: 'needs tables',
}

describe('unsupported scenarios', () => {
    test('are listed once per library', () => {
        const node: RunRecord = { ...unsupported, runtime: 'node' }
        expect(unsupportedNotes([unsupported, node])).toEqual([
            '- rentnerpdf: not supported yet (needs tables)',
        ])
    })

    test('are reported as not supported, not as gate findings', () => {
        const results: BenchmarkResults = {
            environment: {
                date: '2026-11-30T00:00:00.000Z',
                commit: null,
                os: 'test',
                arch: 'x64',
                cpu: 'test',
                cores: 1,
                memoryBytes: 1024,
                runtimes: { bun: '1.4.5' },
                quick: true,
            },
            libraries: [],
            records: [unsupported],
        }
        const report = markdownReport(results)
        expect(report).toContain('| rentnerpdf | bun | not supported |')
        expect(report).toContain('not supported yet (needs tables)')
        expect(report).toContain('All checks passed.')
    })
})
