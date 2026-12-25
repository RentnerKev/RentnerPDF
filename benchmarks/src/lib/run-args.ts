import { isLibraryId, libraryIds } from '../adapters/index.ts'
import type { LibraryId } from '../adapters/Types/adapter.types.ts'
import type { Runtime } from '../measure/Types/result.types.ts'
import { isScenarioId, scenarioIds } from '../scenarios/index.ts'
import type { ScenarioId } from '../scenarios/Types/scenario.types.ts'

export interface RunArgs {
    readonly scenarios: readonly ScenarioId[]
    readonly libraries: readonly LibraryId[]
    readonly runtimes: readonly Runtime[]
    readonly quick: boolean
    readonly s8Reference?: boolean
    readonly s8Large?: boolean
    readonly coldRuns: number
    readonly out?: string
}

function isRuntime(value: string): value is Runtime {
    return value === 'bun' || value === 'node'
}

function list<T extends string>(
    raw: string | undefined,
    all: readonly T[],
    guard: (value: string) => value is T,
    label: string,
): readonly T[] {
    if (raw === undefined) return all
    return raw.split(',').map((value) => {
        const trimmed = value.trim()
        if (!guard(trimmed)) throw new Error(`unknown ${label}: ${trimmed}`)
        return trimmed
    })
}

export const usage = `Usage: bun run bench [options]

  --scenario s1,s2,s4        scenarios to run (default: all: s1–s9,
                             s11, s12, s13)
  --library react-pdf,pdfmake,rentnerpdf
                             libraries to run (default: all); rentnerpdf-wasm
                             is the WebAssembly engine (S10), S14 adds the
                             authoring paths rentnerpdf-factories and
                             rentnerpdf-react (S2, S4 and S12; React also S13)
  --runtime bun,node         runtimes to use (default: all on the PATH)
  --cold-runs <n>            fresh processes per cold-start measurement
                             (default: 10, quick: 3; 0 skips cold starts)
  --quick                    short measurement for smoke tests; numbers are not comparable
  --s8-reference             fixed S8 batch of 1,000 invoices at four workers,
                             also with e-invoices where a library has them
                             (defaults to scenario s8)
  --s8-large                 only the S8 batch of 10,000 invoices with one
                             worker per core (defaults to scenario s8)
  --out <file>               result file (default: results/<timestamp>.json);
                             with --out, results/latest.json and
                             results/report.md stay unchanged
`

const flags: ReadonlySet<string> = new Set([
    '--quick',
    '--s8-reference',
    '--s8-large',
])

export function parseRunArgs(
    args: readonly string[],
    availableRuntimes: readonly Runtime[],
): RunArgs {
    const values = new Map<string, string>()
    for (let index = 0; index < args.length; index += 1) {
        const arg = args[index] ?? ''
        if (flags.has(arg)) continue
        if (!arg.startsWith('--'))
            throw new Error(`unexpected argument: ${arg}`)
        const value = args[index + 1]
        if (value === undefined || value.startsWith('--')) {
            throw new Error(`missing value for ${arg}`)
        }
        values.set(arg.slice(2), value)
        index += 1
    }
    const known = new Set([
        'scenario',
        'library',
        'runtime',
        'cold-runs',
        'out',
    ])
    for (const key of values.keys()) {
        if (!known.has(key)) throw new Error(`unknown option: --${key}`)
    }
    const quick = args.includes('--quick')
    const s8Reference = args.includes('--s8-reference')
    const s8Large = args.includes('--s8-large')
    if (quick && s8Reference) {
        throw new Error('--s8-reference cannot be combined with --quick')
    }
    if (s8Large && (quick || s8Reference)) {
        throw new Error(
            '--s8-large cannot be combined with --quick or --s8-reference',
        )
    }
    const coldRuns = Number(values.get('cold-runs') ?? (quick ? 3 : 10))
    if (!Number.isInteger(coldRuns) || coldRuns < 0) {
        throw new Error('--cold-runs must be a non-negative integer')
    }
    const out = values.get('out')
    return {
        scenarios: list(
            values.get('scenario'),
            s8Reference || s8Large ? ['s8'] : scenarioIds,
            isScenarioId,
            'scenario',
        ),
        libraries: list(
            values.get('library'),
            libraryIds,
            isLibraryId,
            'library',
        ),
        runtimes: list(
            values.get('runtime'),
            availableRuntimes,
            isRuntime,
            'runtime',
        ),
        quick,
        ...(s8Reference ? { s8Reference } : {}),
        ...(s8Large ? { s8Large } : {}),
        coldRuns,
        ...(out ? { out } : {}),
    }
}
