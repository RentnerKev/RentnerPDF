// Generates the published benchmark report, docs/benchmarks.md, and its raw
// data, docs/benchmark-results.json, from the result files of a full run
// (the report workflow uploads them as an artifact).
import { spawnSync } from 'node:child_process'
import { readFile, writeFile } from 'node:fs/promises'
import { join, relative } from 'node:path'
import { fileURLToPath } from 'node:url'
import { publishedReport } from './lib/publish.ts'
import { isBenchmarkResults } from './lib/results.ts'
import { scenarioIds } from './scenarios/index.ts'
import type { BenchmarkResults } from './measure/Types/result.ts'

const usage = `Usage: bun run bench:publish <results.json>... [options]

  --out <file>    the report (default: docs/benchmarks.md)
  --raw <file>    the merged raw data (default: docs/benchmark-results.json)
  --preliminary   mark every number as preliminary (measured before the
                  measuring phase that precedes the release candidate)
  --local <file>  results of a local run, shown in a section of their own
                  (repeatable)
  --note <text>   a note about the run, below the missing scenarios
                  (repeatable Markdown)
`

const repositoryRoot = fileURLToPath(new URL('../../', import.meta.url))

const repositoryUrl = async (): Promise<string> => {
    const manifest: unknown = JSON.parse(
        await readFile(join(repositoryRoot, 'package.json'), 'utf8'),
    )
    if (
        typeof manifest === 'object' &&
        manifest !== null &&
        'homepage' in manifest &&
        typeof manifest.homepage === 'string'
    ) {
        return manifest.homepage.replace(/\/$/, '')
    }
    throw new Error('package.json has no homepage')
}

/** The position of a result file's first scenario in the report. */
const rank = (result: BenchmarkResults): number =>
    Math.min(
        ...result.records.map((record) => scenarioIds.indexOf(record.scenario)),
    )

/** Results in the report's scenario order. */
const ordered = (results: BenchmarkResults[]): BenchmarkResults[] =>
    results.toSorted((a, b) => rank(a) - rank(b))

/** Result files, in the report's scenario order. */
const readResults = async (
    paths: readonly string[],
): Promise<BenchmarkResults[]> =>
    ordered(
        await Promise.all(
            paths.map(async (file) => {
                const parsed: unknown = JSON.parse(await readFile(file, 'utf8'))
                if (!isBenchmarkResults(parsed)) {
                    throw new Error(`not a results file: ${file}`)
                }
                return parsed
            }),
        ),
    )

const main = async (): Promise<void> => {
    const args = process.argv.slice(2)
    if (args.includes('--help') || args.length === 0) {
        process.stdout.write(usage)
        return
    }
    const value = (name: string): string | undefined => {
        const index = args.indexOf(`--${name}`)
        return index < 0 ? undefined : args[index + 1]
    }
    const out = value('out') ?? join(repositoryRoot, 'docs', 'benchmarks.md')
    const raw =
        value('raw') ?? join(repositoryRoot, 'docs', 'benchmark-results.json')
    const files = args.filter(
        (arg, index) =>
            !arg.startsWith('--') &&
            !['--out', '--raw', '--local', '--note'].includes(
                args[index - 1] ?? '',
            ),
    )
    const locals = args.filter((_, index) => args[index - 1] === '--local')
    const notes = args.filter((_, index) => args[index - 1] === '--note')
    const results = await readResults(files)
    const local = await readResults(locals)
    const report = publishedReport(results, {
        rawData: relative(join(out, '..'), raw).replaceAll('\\', '/'),
        repository: await repositoryUrl(),
        preliminary: args.includes('--preliminary'),
        local,
        notes,
    })
    await writeFile(out, report)
    // Local results follow the hosted ones; their environment has no `ci`.
    await writeFile(raw, `${JSON.stringify([...results, ...local], null, 4)}\n`)
    // The repository's formatter (format:check covers docs/).
    const formatted = spawnSync('bun', ['fmt', out, raw], { stdio: 'inherit' })
    if (formatted.status !== 0) throw new Error('bun fmt failed')
    process.stdout.write(`Wrote ${out} and ${raw}\n`)
}

await main()
