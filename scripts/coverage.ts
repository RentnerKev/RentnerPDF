import {
    appendFileSync,
    existsSync,
    mkdirSync,
    readFileSync,
    rmSync,
    writeFileSync,
} from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import {
    formatLcov,
    mergeCoverage,
    readLcov,
    type Coverage,
} from './coverage/lcov.ts'
import { coverageDetails, totalCount, totalsTable } from './coverage/report.ts'
import { measurePackageTests, measureRustTests } from './coverage/rust.ts'
import { root } from './coverage/sources.ts'

// Measures how many executable lines of the shipped sources (core/src and
// web/src) the tests run; .github/CONTRIBUTING.md#test-coverage explains
// the setup and what is left out.
//
//   bun scripts/coverage.ts [rust-tests] [package-tests] [report]
//
// Without a name, it does everything. The two measurements do not need each
// other, so CI runs them at the same time in two jobs and the report in a third.
//
//   --summary <file>   append the report (the GitHub job summary)

const { values, positionals } = parseArgs({
    options: { summary: { type: 'string' } },
    allowPositionals: true,
})

const output = resolve(root, 'coverage')

/** The lines that a measurement leaves for the report, by the name of a file. */
type Results = Readonly<Record<string, Coverage>>

const steps = {
    'rust-tests': async (): Promise<Results> => ({
        'rust-tests': await measureRustTests(output),
    }),
    'package-tests': (): Results => {
        const { rust, typeScript } = measurePackageTests(output)
        return { 'package-tests-rust': rust, typescript: typeScript }
    },
    report: (): Results => {
        report()
        return {}
    },
} as const

/** The files of the measurements that count for a language. */
const languages = [
    {
        name: 'Rust',
        sources: 'core/src',
        measured: ['rust-tests', 'package-tests-rust'],
    },
    { name: 'TypeScript', sources: 'web/src', measured: ['typescript'] },
] as const

function lcovFile(name: string): string {
    return resolve(output, `${name}.lcov`)
}

/** Combines the measurements, and fails after the report if one is missing. */
function report(): void {
    const missing = languages
        .flatMap(({ measured }) => measured)
        .filter((name) => !existsSync(lcovFile(name)))
    const complete = languages
        .filter(({ measured }) =>
            measured.every((name) => !missing.includes(name)),
        )
        .map(({ name, sources, measured }) => {
            const coverage = mergeCoverage(
                measured.map((file) =>
                    readLcov(
                        readFileSync(lcovFile(file), 'utf8'),
                        (path) => path,
                    ),
                ),
            )
            return {
                total: totalCount(name, coverage),
                details: coverageDetails(name, sources, coverage),
            }
        })
    const totals = [
        '## Statement coverage',
        ...missing.map(
            (name) => `**\`${name}\` is missing:** its measurement failed.`,
        ),
        ...(complete.length > 0
            ? [totalsTable(complete.map(({ total }) => total))]
            : []),
    ].join('\n\n')
    const text = `${[totals, ...complete.map(({ details }) => details)].join('\n\n')}\n`
    writeFileSync(resolve(output, 'summary.md'), text)
    if (values.summary !== undefined) appendFileSync(values.summary, text)
    console.log(`${totals}\n\nDetails: coverage/summary.md`)
    if (missing.length > 0) process.exitCode = 1
}

type Step = keyof typeof steps
function isStep(value: string): value is Step {
    return Object.hasOwn(steps, value)
}

const unknown = positionals.find((value) => !isStep(value))
if (unknown !== undefined) {
    throw new Error(`Expected ${Object.keys(steps).join(', ')}; got ${unknown}`)
}
const everything = positionals.length === 0
const selected = everything
    ? (Object.keys(steps) as Step[])
    : positionals.filter(isStep)

mkdirSync(output, { recursive: true })
if (everything) {
    // A report never takes numbers of an earlier run for a failed measurement.
    for (const { measured } of languages) {
        for (const name of measured) rmSync(lcovFile(name), { force: true })
    }
}
for (const step of selected) {
    // eslint-disable-next-line no-await-in-loop -- each measurement needs all processors
    const results = await steps[step]()
    for (const [name, coverage] of Object.entries(results)) {
        writeFileSync(lcovFile(name), formatLcov(coverage))
    }
}
