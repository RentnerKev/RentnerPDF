// Renders a results JSON file (default: results/latest.json) as Markdown.
import { readFile, writeFile } from 'node:fs/promises'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'
import { markdownReport } from './lib/report.ts'
import { isBenchmarkResults } from './lib/results.ts'

const resultsDir = fileURLToPath(new URL('../results', import.meta.url))
const file = process.argv[2] ?? join(resultsDir, 'latest.json')
const parsed: unknown = JSON.parse(await readFile(file, 'utf8'))
if (!isBenchmarkResults(parsed)) throw new Error(`not a results file: ${file}`)
const report = markdownReport(parsed)
await writeFile(join(resultsDir, 'report.md'), report)
process.stdout.write(report)
