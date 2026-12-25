import { describe, expect, test } from 'bun:test'
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { writeRunOutput } from '../../lib/run-output.ts'
import type { BenchmarkResults } from '../../measure/Types/result.types.ts'

const results: BenchmarkResults = {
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
    records: [
        {
            library: 'rentnerpdf',
            scenario: 's8',
            runtime: 'bun',
            unsupported: 'budget run',
        },
    ],
}

const withDirectory = async (
    use: (directory: string) => Promise<void>,
): Promise<void> => {
    const directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-run-output-'))
    try {
        await use(directory)
    } finally {
        await rm(directory, { recursive: true, force: true })
    }
}

describe('writeRunOutput', () => {
    test('makes a default run the latest results and report', () =>
        withDirectory(async (directory) => {
            const file = join(directory, 'stamp.json')
            const report = await writeRunOutput(
                results,
                file,
                undefined,
                directory,
            )
            const json = await readFile(file, 'utf8')
            expect(JSON.parse(json)).toEqual(results)
            expect(await readFile(join(directory, 'latest.json'), 'utf8')).toBe(
                json,
            )
            expect(await readFile(join(directory, 'report.md'), 'utf8')).toBe(
                report,
            )
        }))

    test('keeps the latest results and report for a run with --out', () =>
        withDirectory(async (directory) => {
            // The last full run, before bench:budgets measures one scenario.
            await writeFile(join(directory, 'latest.json'), 'full run')
            await writeFile(join(directory, 'report.md'), 'full report')
            const out = join(directory, '3-s8-bun.json')
            await writeRunOutput(results, out, out, directory)
            expect(JSON.parse(await readFile(out, 'utf8'))).toEqual(results)
            expect(await readFile(join(directory, 'latest.json'), 'utf8')).toBe(
                'full run',
            )
            expect(await readFile(join(directory, 'report.md'), 'utf8')).toBe(
                'full report',
            )
        }))
})
