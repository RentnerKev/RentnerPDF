import { writeFileSync } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import {
    bundlePath,
    buildBundles,
    installedVersion,
    spikeRoot,
} from './build.ts'

/**
 * Runs every (runtime, React build, path, scenario) measurement in its own
 * process, repeated for several rounds (`RPDF_BENCH_ROUNDS`, default 3).
 * Paths of one scenario and runtime run back to back, so their comparison is
 * least affected by background load. Prints Markdown tables (median over
 * rounds of the per-round medians, plus the best round) and writes raw data
 * to `dist/bench.json` or `RPDF_BENCH_OUT`.
 */
interface Summary {
    median: number
    p95: number
    min: number
    mean: number
}

interface ChildResult {
    runtime: string
    react: string
    nodeEnv: string | null
    path: string
    scenario: string
    total: Summary
    js: Summary
    encode: Summary
    rust: Summary
    rustInternal: Summary
    heap: {
        baselineUsed: number
        peakUsedAboveBaseline: number
        heapTotalGrowth: number
    }
    maxRss: number
    sizes: {
        transferBytes: number
        markupBytes: number
        sideChannelBytes: number
        nodes: number
        dataRows: number
    }
}

interface Job {
    runtime: 'node' | 'bun'
    variant: string
    path: string
    scenario: string
}

const scenarios: Record<string, { warmup: number; iterations: number }> = {
    s2: { warmup: 200, iterations: 500 },
    's4-elements': { warmup: 5, iterations: 25 },
    's4-data': { warmup: 20, iterations: 60 },
}
const rounds = Number(process.env.RPDF_BENCH_ROUNDS ?? 3)

const jobs: Job[] = []
for (const scenario of Object.keys(scenarios)) {
    for (const runtime of ['node', 'bun'] as const) {
        for (const pathName of ['own', 'walker', 'react-web', 'react-node']) {
            jobs.push({
                runtime,
                variant: 'react-latest',
                path: pathName,
                scenario,
            })
        }
        jobs.push({
            runtime,
            variant: 'react-19.0.0',
            path: 'react-node',
            scenario,
        })
    }
    jobs.push({
        runtime: 'node',
        variant: 'react-latest-dev',
        path: 'react-web',
        scenario,
    })
}

function command(job: Job): string[] {
    const settings = scenarios[job.scenario] as {
        warmup: number
        iterations: number
    }
    const args = [
        bundlePath(job.variant, 'bench'),
        '--path',
        job.path,
        '--scenario',
        job.scenario,
        '--warmup',
        String(settings.warmup),
        '--iterations',
        String(settings.iterations),
    ]
    return job.runtime === 'node'
        ? ['node', '--expose-gc', ...args]
        : ['bun', ...args]
}

function versionOf(run: string[], cwd = spikeRoot): string {
    return Bun.spawnSync(run, { cwd }).stdout.toString().trim()
}

function keyOf(job: Job): string {
    return `${job.scenario}|${job.runtime}|${job.variant}|${job.path}`
}

await buildBundles()
const machine = {
    date: new Date().toISOString(),
    os: `${os.type()} ${os.release()} (${os.version()})`,
    cpu: os.cpus()[0]?.model ?? 'unknown',
    logicalCores: os.cpus().length,
    memoryGiB: Math.round(os.totalmem() / 2 ** 30),
    node: versionOf(['node', '--version']),
    bun: versionOf(['bun', '--version']),
    rustc: versionOf(
        ['rustc', '--version'],
        path.resolve(spikeRoot, '../../../core'),
    ),
    react: installedVersion('react'),
    reactLegacy: installedVersion('react-19-0'),
    rounds,
}

const results = new Map<string, ChildResult[]>()
for (let round = 1; round <= rounds; round++) {
    for (const [index, job] of jobs.entries()) {
        const child = Bun.spawnSync(command(job), {
            cwd: spikeRoot,
            env: {
                ...process.env,
                NODE_ENV: job.variant.endsWith('-dev')
                    ? 'development'
                    : 'production',
            },
            stderr: 'pipe',
        })
        const line = child.stdout.toString().trim().split('\n').at(-1) ?? ''
        if (child.exitCode !== 0 || !line.startsWith('{')) {
            throw new Error(
                `${JSON.stringify(job)} failed:\n${child.stderr.toString()}`,
            )
        }
        const list = results.get(keyOf(job)) ?? []
        list.push(JSON.parse(line) as ChildResult)
        results.set(keyOf(job), list)
        console.error(
            `[round ${round}/${rounds}, ${index + 1}/${jobs.length}] ${keyOf(job)}`,
        )
    }
}

const out =
    process.env.RPDF_BENCH_OUT ?? path.join(spikeRoot, 'dist', 'bench.json')
writeFileSync(
    out,
    JSON.stringify({ machine, results: Object.fromEntries(results) }, null, 2),
)

function median(values: number[]): number {
    const sorted = values.toSorted((a, b) => a - b)
    const middle = Math.floor(sorted.length / 2)
    return sorted.length % 2
        ? (sorted[middle] as number)
        : ((sorted[middle - 1] as number) + (sorted[middle] as number)) / 2
}

const ms = (value: number) => (value < 10 ? value.toFixed(2) : value.toFixed(1))
const mb = (bytes: number) => (bytes / 2 ** 20).toFixed(1)
const kb = (bytes: number) => (bytes / 1024).toFixed(1)

console.log('## Machine\n')
console.log('```json\n' + JSON.stringify(machine, null, 2) + '\n```\n')
for (const scenario of Object.keys(scenarios)) {
    console.log(`## ${scenario}\n`)
    console.log(
        '| Runtime | React | Path | Total ms (median of rounds) | Best round ms | p95 ms | JS/React ms | Encode ms | Rust ms (incl. crossing) | Rust internal ms | React share | Heap peak MB | RSS peak MB | Transfer KiB | Markup KiB | Side channel KiB | Nodes |',
    )
    console.log(`| ${Array.from({ length: 17 }, () => '---').join(' | ')} |`)
    for (const job of jobs.filter((entry) => entry.scenario === scenario)) {
        const list = results.get(keyOf(job)) ?? []
        const first = list[0]
        if (!first) continue
        const pick = (select: (result: ChildResult) => number) =>
            median(list.map(select))
        const total = pick((result) => result.total.median)
        const js = pick((result) => result.js.median)
        const share = job.path.startsWith('react')
            ? `${((js / total) * 100).toFixed(0)} %`
            : job.path === 'walker'
              ? 'n/a'
              : '0 %'
        const react = `${first.react}${first.nodeEnv === 'development' ? ' dev' : ''}`
        console.log(
            `| ${first.runtime} | ${react} | ${job.path} | ${ms(total)} | ${ms(Math.min(...list.map((result) => result.total.median)))} | ${ms(pick((result) => result.total.p95))} | ${ms(js)} | ${ms(pick((result) => result.encode.median))} | ${ms(pick((result) => result.rust.median))} | ${ms(pick((result) => result.rustInternal.median))} | ${share} | ${mb(pick((result) => result.heap.peakUsedAboveBaseline))} | ${mb(pick((result) => result.maxRss))} | ${kb(first.sizes.transferBytes)} | ${kb(first.sizes.markupBytes)} | ${kb(first.sizes.sideChannelBytes)} | ${first.sizes.nodes} |`,
        )
    }
    console.log('')
}
