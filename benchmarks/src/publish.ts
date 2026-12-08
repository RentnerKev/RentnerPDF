// Publishes results from back-to-back runs of the previous release and the candidate.
import { spawnSync } from 'node:child_process'
import { mkdir, readFile, writeFile } from 'node:fs/promises'
import { dirname, join, relative, resolve } from 'node:path'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'
import { publishedReport } from './lib/publish.ts'
import { performanceSection, replacePerformance } from './lib/publish-readme.ts'
import { isRecord } from './lib/record.ts'
import { compareReleases } from './lib/release-comparison.ts'
import { readBenchmarkResults } from './lib/results.ts'

const usage = `Usage: bun run bench:publish <pair-directories...> [--out <file>] [--raw <file>] [--readme <file>]

Each directory contains baseline.json and candidate.json from the same runner.
Groups with README focus areas also contain comparison.json for pdfmake and React-PDF.
Paths are relative to the repository root. The default outputs are
docs/benchmarks.md and docs/benchmark-results.json. --readme replaces the
Performance section in an existing README.
`
const root = fileURLToPath(new URL('../../', import.meta.url))
const linkFrom = (file: string, target: string): string =>
    relative(dirname(file), target).replaceAll('\\', '/')
const pathKey = (file: string): string =>
    process.platform === 'win32' ? file.toLowerCase() : file

const readReferences = async (file: string) => {
    try {
        return await readBenchmarkResults(file)
    } catch (error) {
        if (isRecord(error) && error.code === 'ENOENT') return undefined
        throw error
    }
}

const formatted = (file: string, content: string): string => {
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

const main = async (): Promise<void> => {
    const { values, positionals } = parseArgs({
        args: process.argv.slice(2),
        allowPositionals: true,
        options: {
            help: { type: 'boolean' },
            out: { type: 'string', default: 'docs/benchmarks.md' },
            raw: { type: 'string', default: 'docs/benchmark-results.json' },
            readme: { type: 'string' },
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

    const inputs = await Promise.all(
        positionals.map(async (directory) => {
            const baselinePath = resolve(root, directory, 'baseline.json')
            const candidatePath = resolve(root, directory, 'candidate.json')
            const comparisonPath = resolve(root, directory, 'comparison.json')
            if (
                [baselinePath, candidatePath, comparisonPath].some((file) =>
                    destinations.has(pathKey(file)),
                )
            )
                throw new Error('An output path would overwrite a measurement')
            const [baseline, candidate, comparison] = await Promise.all([
                readBenchmarkResults(baselinePath),
                readBenchmarkResults(candidatePath),
                readReferences(comparisonPath),
            ])
            return { baseline, candidate, comparison }
        }),
    )
    const comparison = compareReleases(inputs)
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
