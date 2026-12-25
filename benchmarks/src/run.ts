// The benchmark orchestrator starts one fresh process per library, scenario
// and runtime. Load scenarios start one process per batch, level or server.
import { mkdir, writeFile } from 'node:fs/promises'
import { dirname, join } from 'node:path'
import { libraries } from './adapters/index.ts'
import { environment, runtimeVersions } from './lib/environment.ts'
import { installSize } from './lib/install-size.ts'
import { parseRunArgs, usage } from './lib/run-args.ts'
import { writeRunOutput } from './lib/run-output.ts'
import type {
    BenchmarkResults,
    LibraryInfo,
    RunRecord,
} from './measure/Types/result.types.ts'
import { measureRecord } from './orchestrate/index.ts'
import { harnessRoot, outDir, resultsDir } from './orchestrate/paths.ts'
import { isDocumentScenarioId, scenarios } from './scenarios/index.ts'

function recordStatus(record: RunRecord): string {
    if (record.unsupported) return `not supported: ${record.unsupported}\n`
    if (record.error) return `error: ${record.error}\n`
    return 'done\n'
}

async function main(): Promise<void> {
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
    function json(): string {
        return `${JSON.stringify(results, null, 2)}\n`
    }
    await mkdir(dirname(file), { recursive: true })
    // Inputs such as the S5 images are written once, before any process
    // is measured.
    for (const scenario of args.scenarios) {
        if (!isDocumentScenarioId(scenario)) continue
        // eslint-disable-next-line no-await-in-loop -- one scenario at a time keeps the output ordered
        await scenarios[scenario].prepare?.()
    }
    for (const scenario of args.scenarios) {
        for (const library of args.libraries) {
            for (const runtime of args.runtimes) {
                process.stdout.write(`${scenario} ${library} ${runtime} … `)
                // eslint-disable-next-line no-await-in-loop -- measurements must never overlap
                const record = await measureRecord(
                    library,
                    scenario,
                    runtime,
                    args,
                )
                records.push(record)
                process.stdout.write(recordStatus(record))
                // Partial results survive a run that is stopped later.
                // eslint-disable-next-line no-await-in-loop -- see above
                await writeFile(file, json())
            }
        }
    }

    const report = await writeRunOutput(results, file, args.out, resultsDir)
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
