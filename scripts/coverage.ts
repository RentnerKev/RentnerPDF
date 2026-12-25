import { appendFileSync, mkdirSync, writeFileSync } from 'node:fs'
import { resolve } from 'node:path'
import { parseArgs } from 'node:util'
import { coverageDetails, totalCount, totalsTable } from './coverage/report.ts'
import { measureRust } from './coverage/rust.ts'
import { root } from './coverage/sources.ts'
import { measureTypeScript } from './coverage/typescript.ts'

// Measures how many executable lines of the shipped sources (core/src and
// web/src) the tests run; .github/CONTRIBUTING.md#test-coverage explains
// the setup and what is left out.
//
//   bun scripts/coverage.ts [rust] [typescript]   default: both
//   --summary <file>   append the report (the GitHub job summary)

const { values, positionals } = parseArgs({
    options: { summary: { type: 'string' } },
    allowPositionals: true,
})

const output = resolve(root, 'coverage')
const languages = {
    rust: {
        name: 'Rust',
        sources: 'core/src',
        measure: () => measureRust(output),
    },
    typescript: {
        name: 'TypeScript',
        sources: 'web/src',
        measure: () => measureTypeScript(resolve(output, 'typescript')),
    },
} as const

type Language = keyof typeof languages
function isLanguage(value: string): value is Language {
    return Object.hasOwn(languages, value)
}

const unknown = positionals.find((value) => !isLanguage(value))
if (unknown !== undefined) {
    throw new Error(`Expected rust or typescript; got ${unknown}`)
}
const selected = positionals.filter(isLanguage)

const measured = (
    selected.length > 0 ? selected : (Object.keys(languages) as Language[])
).map((language) => {
    const { name, sources, measure } = languages[language]
    const coverage = measure()
    return {
        total: totalCount(name, coverage),
        details: coverageDetails(name, sources, coverage),
    }
})

const totals = `## Statement coverage\n\n${totalsTable(measured.map(({ total }) => total))}\n`
const report = `${totals}\n${measured.map(({ details }) => details).join('\n\n')}\n`
mkdirSync(output, { recursive: true })
writeFileSync(resolve(output, 'summary.md'), report)
if (values.summary !== undefined) appendFileSync(values.summary, report)
console.log(totals)
console.log('Details: coverage/summary.md')
