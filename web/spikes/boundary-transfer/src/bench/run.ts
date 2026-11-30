import { execFileSync, spawnSync } from 'node:child_process'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { cpus, release, totalmem, type } from 'node:os'
import { join } from 'node:path'

import type { BackendId } from '../bindings/Types/binding.types.ts'
import { candidates } from '../encoders/candidates.ts'
import { encodeJson } from '../encoders/json.ts'
import { scenarios } from '../generators/scenarios.ts'
import { cargoWorkspace, resultsDir, spikeRoot, targetDir } from '../paths.ts'
import { decoderSizes, encoderSizes, payloadSizes } from './sizes.ts'
import type {
    ColdSample,
    Environment,
    HeapSample,
    JsonParserResult,
    PairedResult,
    RuntimeId,
    WarmResult,
} from './Types/bench.types.ts'

/**
 * Runs every measurement in separate processes and writes JSON files to
 * `results/`. Usage:
 * `bun src/bench/run.ts [env|sizes|parsers|warm|paired|cold|heap]...`
 * (all when omitted). Requires `bun run build` first.
 */

const runtimes: { id: RuntimeId; command: string; args: string[] }[] = [
    { id: 'node', command: 'node', args: ['--expose-gc'] },
    { id: 'bun', command: 'bun', args: [] },
]
const backends: BackendId[] = ['native', 'wasm']
const coldScenarios = ['s2-invoice', 's12-ledger'] as const
const coldRepeats = 10
const heapRepeats = 3
/** Interleaved rounds of the warm suite; reports use the median round. */
const warmRounds = 3
/** Fresh processes per lane for the paired end-to-end benchmark. */
const pairedRounds = 2

const requested = process.argv.slice(2)
const wants = (part: string): boolean =>
    requested.length === 0 || requested.includes(part)

function script(name: string): string {
    return join(spikeRoot, 'src/bench', name)
}

function runChild<T>(
    runtime: (typeof runtimes)[number],
    file: string,
    args: string[],
): T {
    const result = spawnSync(
        runtime.command,
        [...runtime.args, script(file), ...args],
        {
            cwd: spikeRoot,
            encoding: 'utf8',
            maxBuffer: 64 * 1024 * 1024,
            stdio: ['ignore', 'pipe', 'inherit'],
        },
    )
    const line = result.stdout
        .split('\n')
        .find((entry) => entry.startsWith('RESULT '))
    if (result.status !== 0 || !line) {
        throw new Error(`${runtime.id} ${file} ${args.join(' ')} failed`)
    }
    return JSON.parse(line.slice('RESULT '.length)) as T
}

function write(name: string, data: unknown): void {
    mkdirSync(resultsDir, { recursive: true })
    writeFileSync(
        join(resultsDir, `${name}.json`),
        `${JSON.stringify(data, null, 2)}\n`,
    )
    console.error(`wrote results/${name}.json`)
}

function combinations(): { backend: BackendId; candidate: string }[] {
    return backends.flatMap((backend) =>
        candidates
            .filter(
                (candidate) => backend === 'native' || !candidate.nativeOnly,
            )
            .map((candidate) => ({ backend, candidate: candidate.id })),
    )
}

function lockedVersion(lockfile: string, name: string): string {
    const pattern = new RegExp(`name = "${name}"\\nversion = "([^"]+)"`)
    return pattern.exec(lockfile)?.[1] ?? 'unknown'
}

if (wants('env')) {
    const lockfile = readFileSync(join(cargoWorkspace, 'Cargo.lock'), 'utf8')
    const environment: Environment = {
        date: new Date().toISOString(),
        os: `${type()} ${release()}`,
        cpu: cpus()[0]?.model.trim() ?? 'unknown',
        cores: cpus().length,
        memoryGb: Math.round(totalmem() / 1024 ** 3),
        node: execFileSync('node', ['--version'], { encoding: 'utf8' }).trim(),
        bun: execFileSync('bun', ['--version'], { encoding: 'utf8' }).trim(),
        rustc: execFileSync('rustc', ['--version'], {
            cwd: cargoWorkspace,
            encoding: 'utf8',
        }).trim(),
        napi: lockedVersion(lockfile, 'napi'),
        wasmBindgen: lockedVersion(lockfile, 'wasm-bindgen'),
    }
    write('environment', environment)
}

if (wants('sizes')) {
    write('sizes', {
        payloads: payloadSizes(),
        code: [...encoderSizes(), ...decoderSizes()],
    })
}

if (wants('parsers')) {
    // Rust-only: serde_json vs sonic-rs vs simd-json on the same JSON.
    const jsonDir = join(targetDir, 'json')
    mkdirSync(jsonDir, { recursive: true })
    const files = scenarios.map((scenario) => {
        const file = join(jsonDir, `${scenario.id}.ndjson`)
        const lines = scenario.prepare()().map(encodeJson)
        writeFileSync(file, `${lines.join('\n')}\n`)
        return file
    })
    const result = spawnSync(
        'cargo',
        [
            'run',
            '--locked',
            '--release',
            '-p',
            'transfer-ir',
            '--example',
            'json_parsers',
            '--features',
            'json-parsers',
            '--',
            ...files,
        ],
        {
            cwd: cargoWorkspace,
            encoding: 'utf8',
            stdio: ['ignore', 'pipe', 'inherit'],
        },
    )
    const line = result.stdout
        .split('\n')
        .find((entry) => entry.startsWith('RESULT '))
    if (result.status !== 0 || !line) throw new Error('json_parsers failed')
    write(
        'json-parsers',
        JSON.parse(line.slice('RESULT '.length)) as JsonParserResult[],
    )
}

if (wants('warm')) {
    const results: WarmResult[] = []
    for (let round = 1; round <= warmRounds; round++) {
        for (const runtime of runtimes) {
            for (const { backend, candidate } of combinations()) {
                const run = runChild<WarmResult[]>(runtime, 'warm.ts', [
                    '--backend',
                    backend,
                    '--candidate',
                    candidate,
                ])
                for (const result of run) {
                    result.round = round
                    results.push(result)
                }
            }
        }
        console.error(`warm round ${round} done`)
    }
    write('warm', results)
}

if (wants('paired')) {
    const results: PairedResult[] = []
    for (let round = 1; round <= pairedRounds; round++) {
        for (const runtime of runtimes) {
            for (const backend of backends) {
                results.push(
                    ...runChild<PairedResult[]>(runtime, 'paired.ts', [
                        '--backend',
                        backend,
                    ]),
                )
            }
        }
    }
    write('paired', results)
}

if (wants('cold')) {
    const samples: ColdSample[] = []
    for (const runtime of runtimes) {
        for (const { backend, candidate } of combinations()) {
            for (const scenario of coldScenarios) {
                for (let repeat = 0; repeat < coldRepeats; repeat++) {
                    samples.push(
                        runChild<ColdSample>(runtime, 'cold.ts', [
                            '--backend',
                            backend,
                            '--candidate',
                            candidate,
                            '--scenario',
                            scenario,
                        ]),
                    )
                }
            }
            console.error(`cold ${runtime.id} ${backend} ${candidate} done`)
        }
    }
    write('cold', samples)
}

if (wants('heap')) {
    const samples: HeapSample[] = []
    for (const runtime of runtimes) {
        for (const { backend, candidate } of combinations()) {
            for (const scenario of scenarios) {
                for (let repeat = 0; repeat < heapRepeats; repeat++) {
                    samples.push(
                        runChild<HeapSample>(runtime, 'heap.ts', [
                            '--backend',
                            backend,
                            '--candidate',
                            candidate,
                            '--scenario',
                            scenario.id,
                        ]),
                    )
                }
            }
            console.error(`heap ${runtime.id} ${backend} ${candidate} done`)
        }
    }
    write('heap', samples)
}
