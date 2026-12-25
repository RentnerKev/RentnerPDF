import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import type { BenchmarkResults } from '../measure/Types/result.types.ts'
import { markdownReport } from './report.ts'

/**
 * Writes a finished run to `file` and returns its Markdown report. Only a
 * run without `--out` also replaces `latest.json` and `report.md` in `dir`:
 * the budget, variance and release-pair runs write their own files and must
 * not displace the last full run that `bench:report` renders.
 */
export const writeRunOutput = async (
    results: BenchmarkResults,
    file: string,
    out: string | undefined,
    dir: string,
): Promise<string> => {
    const json = `${JSON.stringify(results, null, 2)}\n`
    const report = markdownReport(results)
    await writeFile(file, json)
    if (out === undefined) {
        await writeFile(join(dir, 'latest.json'), json)
        await writeFile(join(dir, 'report.md'), report)
    }
    return report
}
