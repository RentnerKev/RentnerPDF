// Writes core/src/invoice/validate/structure/{cii,ubl,words}.rs: compact,
// bit-packed tables of what the official XML schemas of electronic invoices
// allow, as far as it is reachable from the root elements: the elements of
// each complex type in order with their cardinality, the attributes of each
// value and the lexical data types of values and attributes. words.rs holds
// the words of the element names that both syntaxes share. The schemas are the CII
// D16B subset (UN/CEFACT) and UBL 2.1 Invoice and CreditNote (OASIS) of
// the pinned KoSIT XRechnung configuration, whose SHA-256 checksum is
// verified before use. Run with `--check` to compare.
//
//     bun scripts/generate-invoice-schemas.ts [--check] [--tools <dir>]
import { rmSync } from 'node:fs'
import { parseArgs } from 'node:util'
import { bitsFor } from './invoice-schemas/bits.ts'
import { rustModule, wordsModule } from './invoice-schemas/rust-modules.ts'
import { syntaxes } from './invoice-schemas/syntaxes.ts'
import { buildTables, compare } from './invoice-schemas/tables.ts'
import type { Tables } from './invoice-schemas/Types/tables.types.ts'
import {
    defaultToolsDirectory,
    verifiedTool,
    xrechnung,
} from './standards/tools.ts'
import { extractKositConfiguration } from './standards/validators.ts'
import { writeOrCheck } from './unicode-data-generator.ts'

const args = parseArgs({
    options: {
        check: { type: 'boolean', default: false },
        tools: { type: 'string', default: defaultToolsDirectory },
    },
}).values

const configuration = verifiedTool(xrechnung, args.tools)
if (configuration === undefined)
    throw new Error(
        'The verified KoSIT configuration is missing: run bun scripts/validate-pdf.ts --install',
    )
const workspace = extractKositConfiguration(configuration)
let built: Tables[]
try {
    built = syntaxes.map((syntax) => buildTables(workspace, syntax))
} finally {
    rmSync(workspace, { recursive: true, force: true })
}

const words = [
    ...new Set(
        built.flatMap((tables) =>
            tables.elements.flatMap((entry) => entry.words),
        ),
    ),
].toSorted((a, b) => a.length - b.length || compare(a, b))
const wordBits = bitsFor(words.length)
if (wordBits > 16) throw new Error('Too many words')
const wordIndex = new Map(words.map((word, index) => [word, index]))
const outputs: [string, string][] = [
    ...built.map(
        (tables) =>
            [
                `${tables.syntax.module}.rs`,
                rustModule(tables, wordIndex, wordBits),
            ] as [string, string],
    ),
    ['words.rs', wordsModule(words, wordBits)],
]
for (const [file, text] of outputs) {
    writeOrCheck(
        new URL(
            `../core/src/invoice/validate/structure/${file}`,
            import.meta.url,
        ),
        text,
        args.check,
        `core/src/invoice/validate/structure/${file} is out of date: run bun scripts/generate-invoice-schemas.ts`,
    )
}
for (const tables of built) {
    const names = tables.elements.reduce(
        (sum, entry) => sum + entry.words.length,
        0,
    )
    console.log(
        `${tables.syntax.module}.rs: ${tables.types.length} types, ${tables.elements.length} elements (${names} words), ${tables.particles.length} particles, ${tables.attributes.length} attributes`,
    )
}
console.log(
    `words.rs: ${words.length} words, ${words.join('').length} characters`,
)
