// The benchmark orchestrator starts one fresh process per library, scenario
// and runtime. Load scenarios start one process per batch, level or server.
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { libraries } from './adapters/index.ts'
import { environment, runtimeVersions } from './lib/environment.ts'
import { installSize } from './lib/install-size.ts'
import { markdownReport } from './lib/report.ts'
import { parseRunArgs, usage } from './lib/run-args.ts'
import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from './measure/Types/result.ts'
import { measureRecord } from './orchestrate/index.ts'
import { harnessRoot, outDir, resultsDir } from './orchestrate/paths.ts'
import { isDocumentScenarioId, scenarios } from './scenarios/index.ts'

const recordStatus = (record: RunRecord): string => {
    if (record.unsupported) return `not supported: ${record.unsupported}\n`
    if (record.error) return `error: ${record.error}\n`
    return 'done\n'
}

const main = async (): Promise<void> => {
    if (process.argv.includes('--help')) {
        process.stdout.write(usage)
        return
    }
    const versions = runtimeVersions()
    const available = (['bun', 'node'] as const).filter(
        (runtime) => versions[runtime] !== undefined,
    )
    const args = parseRunArgs(process.argv.slice(2), available)
    const missing = args.runtimes.filter((runtime) => !versions[runtime])
    if (missing.length > 0)
        throw new Error(`not on PATH: ${missing.join(', ')}`)
    await mkdir(outDir, { recursive: true })

    const libraryInfo: LibraryInfo[] = await Promise.all(
        args.libraries.map(async (id) => {
            const library = libraries[id]
            const { packageName, referenceEngine } = library
            const size = library.installSize
                ? await library.installSize().catch(() => undefined)
                : await installSize(
                      harnessRoot,
                      packageName,
                      library.requiredPackages,
                  )
            return {
                id,
                packageName,
                version: size?.version ?? 'not built',
                ...(referenceEngine === undefined ? {} : { referenceEngine }),
                installBytes: size?.bytes ?? Number.NaN,
                installPackages: size?.packages ?? 0,
            }
        }),
    )

    const records: RunRecord[] = []
    const results: BenchmarkResults = {
        environment: environment(versions, args.quick),
        libraries: libraryInfo,
        records,
    }
    const stamp = results.environment.date.replaceAll(/[:.]/g, '-')
    const file = args.out ?? join(resultsDir, `${stamp}.json`)
    const json = (): string => `${JSON.stringify(results, null, 2)}\n`
    await mkdir(dirname(file), { recursive: true })
    // Inputs such as the S5 images are written once, before any process
    // is measured.
    for (const scenario of args.scenarios) {
        if (!isDocumentScenarioId(scenario)) continue
        // oxlint-disable-next-line no-await-in-loop -- one scenario at a time keeps the output ordered
        await scenarios[scenario].prepare?.()
    }
    for (const scenario of args.scenarios) {
        for (const library of args.libraries) {
            for (const runtime of args.runtimes) {
                process.stdout.write(`${scenario} ${library} ${runtime} … `)
                // oxlint-disable-next-line no-await-in-loop -- measurements must never overlap
                const record = await measureRecord(
                    library,
                    scenario,
                    runtime,
                    args,
                )
                records.push(record)
                process.stdout.write(recordStatus(record))
                // Partial results survive a run that is stopped later.
                // oxlint-disable-next-line no-await-in-loop -- see above
                await writeFile(file, json())
            }
        }
    }

    await writeFile(file, json())
    await writeFile(join(resultsDir, 'latest.json'), json())
    const report = markdownReport(results)
    await writeFile(join(resultsDir, 'report.md'), report)
    process.stdout.write(`\n${report}\nResults: ${file}\n`)
    if (
        records.some(
            (record) =>
                record.error || (!record.unsupported && !record.gate?.passed),
        )
    ) {
        process.exitCode = 1
    }
}

await main()
