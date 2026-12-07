// Renders a results JSON file (default: results/latest.json) as Markdown.
import { writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { markdownReport } from './lib/report.ts'
import { readBenchmarkResults } from './lib/results.ts'
import { resultsDir } from './orchestrate/paths.ts'

const file = process.argv[2] ?? join(resultsDir, 'latest.json')
const report = markdownReport(await readBenchmarkResults(file))
await writeFile(join(resultsDir, 'report.md'), report)
process.stdout.write(report)
