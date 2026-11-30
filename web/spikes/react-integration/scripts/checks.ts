import { bundlePath, buildBundles, spikeRoot } from './build.ts'

/** Runs the behavior checks across runtimes and React versions; prints a matrix. */
interface CheckLine {
    readonly group: string
    readonly name: string
    readonly ok: boolean
    readonly info?: boolean
    readonly detail: string
}

interface RunOutput {
    readonly runtime: string
    readonly react: string
    readonly nodeEnv: string | null
    readonly results: CheckLine[]
}

const runs: { label: string; command: string[] }[] = [
    { label: 'bun · TS source · dev', command: ['bun', 'src/checks/main.ts'] },
    {
        label: 'node · latest',
        command: ['node', bundlePath('react-latest', 'checks')],
    },
    {
        label: 'bun · latest',
        command: ['bun', bundlePath('react-latest', 'checks')],
    },
    {
        label: 'node · 19.0.0',
        command: ['node', bundlePath('react-19.0.0', 'checks')],
    },
    {
        label: 'bun · 19.0.0',
        command: ['bun', bundlePath('react-19.0.0', 'checks')],
    },
    {
        label: 'node · latest · dev',
        command: ['node', bundlePath('react-latest-dev', 'checks')],
    },
]

await buildBundles()
const outputs: { label: string; output: RunOutput }[] = []
let failed = false
for (const run of runs) {
    const child = Bun.spawnSync(run.command, { cwd: spikeRoot, stderr: 'pipe' })
    const lines = child.stdout.toString().trim().split('\n')
    const last = lines.at(-1) ?? ''
    if (!last.startsWith('{')) {
        console.error(`${run.label}: no result\n${child.stderr.toString()}`)
        failed = true
        continue
    }
    const output = JSON.parse(last) as RunOutput
    if (child.exitCode !== 0) failed = true
    outputs.push({ label: run.label, output })
}

const header = [
    'Check',
    ...outputs.map(
        ({ label, output }) =>
            `${label} (${output.runtime}, React ${output.react})`,
    ),
]
console.log(`| ${header.join(' | ')} |`)
console.log(`| ${header.map(() => '---').join(' | ')} |`)
const names =
    outputs[0]?.output.results.map(
        (result) => `${result.group}: ${result.name}`,
    ) ?? []
for (const name of names) {
    const cells = outputs.map(({ output }) => {
        const result = output.results.find(
            (entry) => `${entry.group}: ${entry.name}` === name,
        )
        if (!result) return 'missing'
        if (result.info) return 'info'
        return result.ok ? 'pass' : 'FAIL'
    })
    console.log(`| ${name} | ${cells.join(' | ')} |`)
}
console.log('\nDetails that differ between runs:')
for (const name of names) {
    const details = new Set(
        outputs.map(
            ({ output }) =>
                output.results.find(
                    (entry) => `${entry.group}: ${entry.name}` === name,
                )?.detail,
        ),
    )
    if (details.size > 1) {
        console.log(`- ${name}`)
        for (const { label, output } of outputs) {
            const detail = output.results.find(
                (entry) => `${entry.group}: ${entry.name}` === name,
            )?.detail
            console.log(`  - ${label}: ${detail?.slice(0, 300)}`)
        }
    }
}
process.exitCode = failed ? 1 : 0
