// The validation corpus: the valid invoices that
// scripts/generate-invoice-corpus.ts writes and the cases that edit them
// into invalid ones, each with the findings that the KoSIT Validator
// reported when the case was recorded.
import { readdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import { fileURLToPath } from 'node:url'

export const corpusDirectory = fileURLToPath(
    new URL('../../fixtures/e-invoices/validation/', import.meta.url),
)
const casesDirectory = join(corpusDirectory, 'cases')

/**
 * The rule identifiers of the findings by severity, sorted. A schema error
 * of the XML Schema has the identifier `XSD`; the KoSIT Validator does not
 * check the Schematron rules of an invoice with one.
 */
export interface ExpectedFindings {
    readonly errors: readonly string[]
    readonly warnings: readonly string[]
}

export interface InvoiceCase {
    readonly name: string
    /** A file of the corpus directory that the edits change. */
    readonly base: string
    /** Text to find exactly once and its replacement, applied in order. */
    readonly edits: readonly (readonly [string, string])[]
    /** What KoSIT reported; empty lists for a valid invoice. */
    readonly expected: ExpectedFindings
    /** Why and what RentnerPDF reports instead, where it deviates on purpose. */
    readonly deviation?: {
        readonly reason: string
        readonly findings: ExpectedFindings
    }
}

interface CaseFile {
    readonly file: string
    readonly cases: InvoiceCase[]
}

/** The XML of a case: its base with the edits applied. */
export function caseXml({ name, base, edits }: InvoiceCase): string {
    let xml = readFileSync(join(corpusDirectory, base), 'utf8')
    for (const [find, replace] of edits) {
        const first = xml.indexOf(find)
        if (first < 0 || xml.indexOf(find, first + 1) >= 0)
            throw new Error(
                `${name}: the text to edit must occur exactly once: ${find}`,
            )
        xml = xml.slice(0, first) + replace + xml.slice(first + find.length)
    }
    return xml
}

function caseFiles(): CaseFile[] {
    return readdirSync(casesDirectory)
        .filter((file) => file.endsWith('.json'))
        .toSorted()
        .map((file) => ({
            file,
            cases: JSON.parse(
                readFileSync(join(casesDirectory, file), 'utf8'),
            ) as InvoiceCase[],
        }))
}

/** Every valid invoice of the corpus as a case without edits. */
function validCases(): InvoiceCase[] {
    return readdirSync(corpusDirectory)
        .filter((file) => file.endsWith('.xml'))
        .toSorted()
        .map((file) => ({
            name: file.replace(/\.xml$/, ''),
            base: file,
            edits: [],
            expected: { errors: [], warnings: [] },
        }))
}

/** The valid invoices, then the cases of each file in order. */
export function invoiceCases(): InvoiceCase[] {
    return [...validCases(), ...caseFiles().flatMap(({ cases }) => cases)]
}

/** Writes the findings that KoSIT reported into the files of the cases. */
export function recordExpected(
    expected: ReadonlyMap<string, ExpectedFindings>,
): void {
    for (const { file, cases } of caseFiles()) {
        const updated = cases.map(
            ({ name, base, edits, expected: recorded, deviation }) => {
                const found: InvoiceCase = {
                    name,
                    base,
                    edits,
                    expected: expected.get(name) ?? recorded,
                }
                return deviation === undefined
                    ? found
                    : Object.assign(found, { deviation })
            },
        )
        writeFileSync(
            join(casesDirectory, file),
            `${JSON.stringify(updated, null, 4)}\n`,
        )
    }
}
