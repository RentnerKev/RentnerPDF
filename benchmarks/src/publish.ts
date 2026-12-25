// Publishes measured RentnerPDF releases and their comparison.
import { spawnSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import { publishedReport } from './lib/publish.ts'
import { performanceSection, replacePerformance } from './lib/publish-readme.ts'
import { isRecord } from './lib/record.ts'
import {
    comparePublishedReleases,
    compareReleases,
} from './lib/release-comparison.ts'
import { readBenchmarkResults } from './lib/results.ts'

const usage = `Usage: bun run bench:publish <pair-directories...> [--published-baseline <file>] [--out <file>] [--raw <file>] [--readme <file>]

Each directory contains baseline.json and candidate.json from one runner and,
for a README focus scenario, comparison.json. Reports that compared separate
runs pass directories with candidate.json and the previous release's published
docs/benchmark-results.json as --published-baseline.
Paths are relative to the repository root. The default outputs are
docs/benchmarks.md and docs/benchmark-results.json. --readme replaces the
Performance section in an existing README.
`
const root = fileURLToPath(new URL('../../', import.meta.url))
function linkFrom(file: string, target: string): string {
    return relative(dirname(file), target).replaceAll('\\', '/')
}
function pathKey(file: string): string {
    return process.platform === 'win32' ? file.toLowerCase() : file
}

async function readReferences(file: string) {
    try {
        return await readBenchmarkResults(file)
    } catch (error) {
        if (isRecord(error) && error.code === 'ENOENT') return undefined
        throw error
    }
}

function formatted(file: string, content: string): string {
    const result = spawnSync(
        process.execPath,
        ['--no-env-file', 'fmt', '--no-script', `--stdin-filepath=${file}`],
        {
            cwd: root,
            encoding: 'utf8',
            input: content,
            maxBuffer: Buffer.byteLength(content) * 3 + 1024 ** 2,
        },
    )
    if (result.status !== 0)
        throw new Error(
            `Could not format ${file}: ${result.stderr || result.error}`,
        )
    return result.stdout
}

async function main(): Promise<void> {
    const { values, positionals } = parseArgs({
        args: process.argv.slice(2),
        allowPositionals: true,
        options: {
            help: { type: 'boolean' },
            out: { type: 'string', default: 'docs/benchmarks.md' },
            raw: { type: 'string', default: 'docs/benchmark-results.json' },
            readme: { type: 'string' },
            'published-baseline': { type: 'string' },
        },
    })
    if (values.help) {
        process.stdout.write(usage)
        return
    }
    if (positionals.length === 0) throw new Error(usage)
    const out = resolve(root, values.out)
    const raw = resolve(root, values.raw)
    const readme =
        values.readme === undefined ? undefined : resolve(root, values.readme)
    const outputs = readme === undefined ? [out, raw] : [out, raw, readme]
    const destinations = new Set(outputs.map(pathKey))
    if (destinations.size !== outputs.length)
        throw new Error('Report, raw data and README paths must be distinct')

    const groups = positionals.map((directory) => ({
        baseline: resolve(root, directory, 'baseline.json'),
        candidate: resolve(root, directory, 'candidate.json'),
        comparison: resolve(root, directory, 'comparison.json'),
    }))
    const published = values['published-baseline']
    const inputs = groups.flatMap(({ baseline, candidate, comparison }) =>
        published ? [candidate] : [baseline, candidate, comparison],
    )
    if (published) inputs.push(resolve(root, published))
    if (inputs.some((file) => destinations.has(pathKey(file))))
        throw new Error('An output path would overwrite a measurement')

    const comparison = published
        ? comparePublishedReleases(
              JSON.parse(await readFile(resolve(root, published), 'utf8')),
              await Promise.all(
                  groups.map(({ candidate }) =>
                      readBenchmarkResults(candidate),
                  ),
              ),
          )
        : compareReleases(
              await Promise.all(
                  groups.map(async (group) => {
                      const [baseline, candidate, reference] =
                          await Promise.all([
                              readBenchmarkResults(group.baseline),
                              readBenchmarkResults(group.candidate),
                              readReferences(group.comparison),
                          ])
                      return { baseline, candidate, comparison: reference }
                  }),
              ),
          )
    const manifest: unknown = JSON.parse(
        await readFile(join(root, 'package.json'), 'utf8'),
    )
    if (!isRecord(manifest) || typeof manifest.homepage !== 'string')
        throw new Error('package.json has no homepage')
    const repository = manifest.homepage.replace(/\/$/, '')
    const files = [
        {
            path: out,
            content: formatted(
                out,
                publishedReport(comparison, {
                    repository,
                    rawData: linkFrom(out, raw),
                    readme: linkFrom(out, readme ?? join(root, 'README.md')),
                }),
            ),
        },
        {
            path: raw,
            content: formatted(raw, JSON.stringify(comparison.groups, null, 4)),
        },
    ]
    if (readme !== undefined) {
        const section = performanceSection(comparison, {
            repository,
            report: linkFrom(readme, out),
        })
        files.push({
            path: readme,
            content: replacePerformance(
                await readFile(readme, 'utf8'),
                formatted(readme, section),
            ),
        })
    }
    await Promise.all(
        files.map(async (file) => {
            await mkdir(dirname(file.path), { recursive: true })
            await writeFile(file.path, file.content)
        }),
    )
    process.stdout.write(`Wrote ${outputs.join(', ')}\n`)
}

await main()
