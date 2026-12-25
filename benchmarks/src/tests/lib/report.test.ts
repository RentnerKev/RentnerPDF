import { describe, expect, test } from 'bun:test'
import {
    authoringSection,
    librariesTable,
    markdownReport,
    unsupportedNotes,
} from '../../lib/report.ts'
import type {
    BenchmarkResults,
    RunRecord,
    WarmResult,
} from '../../measure/Types/result.types.ts'
import { installSize } from '../../lib/install-size.ts'
import { harnessRoot } from '../../orchestrate/paths.ts'

const unsupported: RunRecord = {
    library: 'rentnerpdf',
    scenario: 's2',
    runtime: 'bun',
    unsupported: 'needs tables',
}

describe('library metadata', () => {
    test('labels the Typst engine version separately from its binding', () => {
        const table = librariesTable([
            {
                id: 'typst',
                packageName: '@myriaddreamin/typst-ts-node-compiler',
                version: '0.7.0',
                referenceEngine: 'Typst 0.14.2 typesetting engine',
                installBytes: 1024,
                installPackages: 2,
            },
        ])
        expect(table).toContain('Reference engine')
        expect(table).toContain(
            '| typst | @myriaddreamin/typst-ts-node-compiler | 0.7.0 | 1.0 KiB | 2 | Typst 0.14.2 typesetting engine |',
        )
    })

    test('counts the pdf-lib adapter font package once', async () => {
        const [plain, withFont, duplicate] = await Promise.all([
            installSize(harnessRoot, 'pdf-lib'),
            installSize(harnessRoot, 'pdf-lib', ['@pdf-lib/fontkit']),
            installSize(harnessRoot, 'pdf-lib', [
                '@pdf-lib/fontkit',
                '@pdf-lib/fontkit',
            ]),
        ])
        expect(withFont.bytes).toBeGreaterThan(plain.bytes)
        expect(withFont.packages).toBeGreaterThan(plain.packages)
        expect(duplicate).toEqual(withFont)
    })
})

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

describe('gate findings', () => {
    test('keep multi-line details and errors in one table row', () => {
        const record: RunRecord = {
            library: 'pdfmake',
            scenario: 's2',
            runtime: 'bun',
            error: 'cold start: Error: boom\n    at render (adapter.ts:1:1)',
            gate: {
                passed: false,
                checks: [
                    {
                        name: 'qpdf',
                        status: 'failed',
                        required: true,
                        detail: 'checking out.pdf\nPDF Version: 1.7 | 2.0\r\nFile is not encrypted',
                    },
                ],
            },
        }
        const report = markdownReport({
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
            records: [record],
        })
        const findings = report
            .slice(report.indexOf('## Gate findings'))
            .split('\n')
            .filter((line) => line.startsWith('| pdfmake |'))
        expect(findings).toEqual([
            '| pdfmake | s2 | bun | run | error | cold start: Error: boom at render (adapter.ts:1:1) |',
            '| pdfmake | s2 | bun | qpdf | failed | checking out.pdf PDF Version: 1.7 / 2.0 File is not encrypted |',
        ])
    })
})

describe('scenario notes', () => {
    test('follow the scenario table', () => {
        const record: RunRecord = {
            library: 'pdfmake',
            scenario: 's3',
            runtime: 'bun',
            unsupported: 'test',
        }
        const report = markdownReport({
            environment: {
                date: '2026-12-01T00:00:00.000Z',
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
            records: [record],
        })
        expect(report).toContain('## S3 – 100-page text report')
        expect(report).toContain('> Headings have no keep-with-next')
    })
})

function warm(medianMs: number, renderHeapBytes?: number): WarmResult {
    return {
        setupMs: 1,
        firstRenderMs: medianMs * 2,
        warm: {
            samples: 3,
            medianMs,
            p95Ms: medianMs,
            meanMs: medianMs,
            minMs: medianMs,
            maxMs: medianMs,
            ci95Ms: 0,
        },
        throughput: { documents: 3, docsPerSecond: 1000 / medianMs },
        memory: {
            maxRssBytes: 1024 ** 2,
            heapUsedBytes: 2 * 1024 ** 2,
            externalBytes: 0,
            arrayBuffersBytes: 0,
            ...(renderHeapBytes === undefined ? {} : { renderHeapBytes }),
        },
        outputBytes: 1024,
        gcBetweenSamples: true,
    }
}
function timedRecord(
    library: RunRecord['library'],
    medianMs: number,
): RunRecord {
    return {
        library,
        scenario: 's2',
        runtime: 'node',
        warm: warm(medianMs, 512 * 1024),
        gate: { passed: true, checks: [] },
    }
}

describe('S14 authoring paths', () => {
    test('compare each path with the factories', () => {
        const section = authoringSection([
            timedRecord('rentnerpdf-factories', 4),
            timedRecord('rentnerpdf', 5),
            timedRecord('rentnerpdf-react', 6),
        ])
        expect(section).toContain('## S14 – Authoring paths')
        expect(section).toContain(
            '| S2 | node | factories | pass | 4.00 ms | – | 8.00 ms | 512.0 KiB | 2.0 MiB | – |',
        )
        expect(section).toContain(
            '| S2 | node | own JSX runtime | pass | 5.00 ms | +1.00 ms (1.25×) |',
        )
        expect(section).toContain(
            '| S2 | node | React | pass | 6.00 ms | +2.00 ms (1.50×) |',
        )
    })

    test('stay out of reports without the other paths', () => {
        expect(authoringSection([timedRecord('rentnerpdf', 5)])).toBe('')
    })
})
