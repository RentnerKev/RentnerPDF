// Writes core/src/invoice/validate/codes/lists.rs: the code lists of
// EN 16931 that the validation of electronic invoices checks (BR-CL), from
// the genericode files of the European Commission. The ZIP of the files is
// pinned with its SHA-256 checksum and downloaded into the tools directory
// of the standards checks unless it is there. Run with `--check` to compare.
//
//     bun --no-env-file scripts/generate-invoice-code-lists.ts [--check] [--tools <dir>]
import { spawnSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { parseArgs } from 'node:util'
import { inflateRawSync } from 'node:zlib'
import {
    defaultToolsDirectory,
    installTool,
    type Tool,
} from './standards/tools.ts'
import { writeOrCheck } from './unicode-data-generator.ts'

const version = '2026-05-15'

/**
 * The code lists of EN 16931 of the European Commission (CC BY 4.0), the
 * release whose lists the CEN validation artefacts 1.3.16 of the pinned
 * KoSIT configuration use.
 */
const codeLists: Tool = {
    name: 'EN 16931 code lists of the European Commission',
    version,
    url: `https://ec.europa.eu/digital-building-blocks/sites/download/attachments/467108974/digital-genericodes-${version}.zip`,
    sha256: 'b10ac254517f3173311498e200829483cdca3c11f4d8046820c72e53ced0c926',
    file: `digital-genericodes-${version}.zip`,
}

/**
 * Codes that the CEN validation artefacts 1.3.16, which the pinned KoSIT
 * Validator runs, accept beyond the Commission's list. The validation
 * follows KoSIT, since the Standards workflow compares the two; newer lists
 * come with a later KoSIT update. A change that the list makes itself fails
 * the generation, so it is removed here.
 */
const additions: Readonly<Record<string, readonly string[]>> = {
    // B, "transferred (VAT)": the split payment of Italy.
    '5305': ['B'],
    // The dobra of São Tomé and Príncipe before its redenomination.
    Currency: ['STD'],
    // Electronic address schemes that the Commission withdrew since.
    EAS: ['0219', '0220'],
}

/** Codes of the Commission's list that the artefacts do not accept yet. */
const removals: Readonly<Record<string, readonly string[]>> = {
    // The dobra since its redenomination.
    Currency: ['STN'],
}

/**
 * The CII artefacts check country codes (BR-CL-14, BR-CL-15, BR-CO-09)
 * against a list with AN, the former Netherlands Antilles, in place of SS,
 * South Sudan.
 */
const ciiCountries = { added: 'AN', removed: 'SS' } as const

/**
 * The UBL artefacts check the subject codes of notes (BR-CL-08) against an
 * older UNTDID 4451 without these codes.
 */
const ublTextSubjectsMissing = [
    'BAT',
    'BAU',
    'BAV',
    'BAW',
    'BAX',
    'BAY',
    'BAZ',
    'BBA',
    'BBB',
    'BMF',
    'BMG',
    'BMH',
    'CCJ',
    'CCK',
    'CCL',
    'CCM',
    'CCN',
    'CCO',
] as const

/** Keys of a block whose first key is stored in full. */
const BLOCK = 32

const { values } = parseArgs({
    options: {
        check: { type: 'boolean', default: false },
        tools: { type: 'string' },
    },
})

/** The files of a ZIP archive by name, stored or deflated. */
function unzip(zip: Buffer): Map<string, string> {
    const end = zip.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]))
    if (end < 0) throw new Error('No ZIP archive: the end record is missing')
    const count = zip.readUInt16LE(end + 10)
    let entry = zip.readUInt32LE(end + 16)
    const files = new Map<string, string>()
    for (let index = 0; index < count; index++) {
        if (zip.readUInt32LE(entry) !== 0x02014b50)
            throw new Error('Broken ZIP archive: a central record is missing')
        const method = zip.readUInt16LE(entry + 10)
        const size = zip.readUInt32LE(entry + 20)
        const nameLength = zip.readUInt16LE(entry + 28)
        const extraLength = zip.readUInt16LE(entry + 30)
        const commentLength = zip.readUInt16LE(entry + 32)
        const local = zip.readUInt32LE(entry + 42)
        const name = zip.toString('utf8', entry + 46, entry + 46 + nameLength)
        entry += 46 + nameLength + extraLength + commentLength
        if (zip.readUInt32LE(local) !== 0x04034b50)
            throw new Error(`Broken ZIP archive: ${name} has no local header`)
        const start =
            local +
            30 +
            zip.readUInt16LE(local + 26) +
            zip.readUInt16LE(local + 28)
        const data = zip.subarray(start, start + size)
        if (method !== 0 && method !== 8)
            throw new Error(`${name}: unsupported compression ${method}`)
        files.set(
            name,
            (method === 8 ? inflateRawSync(data) : data).toString('utf8'),
        )
    }
    return files
}

const entities: Readonly<Record<string, string>> = {
    amp: '&',
    lt: '<',
    gt: '>',
    quot: '"',
    apos: "'",
}

/** Character data with its references resolved. */
function decode(text: string, file: string): string {
    return text.replace(/&([^;]*);?/g, (reference, name: string) => {
        if (!reference.endsWith(';'))
            throw new Error(`${file}: broken reference ${reference}`)
        if (name.startsWith('#x'))
            return String.fromCodePoint(Number.parseInt(name.slice(2), 16))
        if (name.startsWith('#'))
            return String.fromCodePoint(Number.parseInt(name.slice(1), 10))
        const character = entities[name]
        if (character === undefined)
            throw new Error(`${file}: unknown entity ${reference}`)
        return character
    })
}

/** The index after the next `token` from `from`. */
function after(xml: string, token: string, from: number, file: string): number {
    const index = xml.indexOf(token, from)
    if (index < 0) throw new Error(`${file}: ${token} is missing`)
    return index + token.length
}

/** The end of a tag that starts at `from`, quoted `>` skipped. */
function tagEnd(xml: string, from: number, file: string): number {
    let quote = ''
    for (let index = from; index < xml.length; index++) {
        const character = xml[index]!
        if (quote !== '') {
            if (character === quote) quote = ''
        } else if (character === '"' || character === "'") {
            quote = character
        } else if (character === '>') {
            return index
        }
    }
    throw new Error(`${file}: a tag is not closed`)
}

const localName = (name: string) => name.slice(name.indexOf(':') + 1)

interface Genericode {
    readonly version: string
    /** The values of each row by the identifier of their column. */
    readonly rows: readonly Readonly<Record<string, string>>[]
}

/**
 * The version and the rows of a genericode file, read with a small
 * tokenizer for the XML that these files use: elements, attributes,
 * character data, comments and processing instructions.
 */
function genericode(xml: string, file: string): Genericode {
    const open: string[] = []
    const rows: Record<string, string>[] = []
    let row: Record<string, string> | undefined
    let column: string | undefined
    let listVersion: string | undefined
    let text = ''
    let index = 0
    while (index < xml.length) {
        const tag = xml.indexOf('<', index)
        text += decode(xml.slice(index, tag < 0 ? xml.length : tag), file)
        if (tag < 0) break
        if (xml.startsWith('<!--', tag)) {
            index = after(xml, '-->', tag, file)
            continue
        }
        if (xml.startsWith('<?', tag)) {
            index = after(xml, '?>', tag, file)
            continue
        }
        if (xml.startsWith('<![CDATA[', tag)) {
            index = after(xml, ']]>', tag, file)
            text += xml.slice(tag + 9, index - 3)
            continue
        }
        if (xml.startsWith('<!', tag))
            throw new Error(`${file}: declarations are not supported`)
        const end = tagEnd(xml, tag, file)
        const content = xml.slice(tag + 1, end)
        index = end + 1
        if (content.startsWith('/')) {
            const name = localName(content.slice(1).trim())
            if (open.pop() !== name)
                throw new Error(`${file}: </${name}> does not match`)
            if (name === 'SimpleValue' && row !== undefined && column) {
                if (column in row)
                    throw new Error(`${file}: column ${column} repeats`)
                row[column] = text
            } else if (name === 'Value') {
                column = undefined
            } else if (name === 'Row' && row !== undefined) {
                rows.push(row)
                row = undefined
            } else if (name === 'Version' && open.at(-1) === 'Identification') {
                listVersion = text.trim()
            }
            text = ''
            continue
        }
        const selfClosing = content.endsWith('/')
        const qualified = /^[^\s/]+/.exec(content)?.[0] ?? ''
        const name = localName(qualified)
        const attributes = new Map<string, string>()
        for (const [, attribute, double, single] of content
            .slice(qualified.length)
            .matchAll(/([\w:.-]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g))
            attributes.set(
                localName(attribute!),
                decode(double ?? single ?? '', file),
            )
        if (name === 'Row' && open.at(-1) === 'SimpleCodeList') row = {}
        if (name === 'Value') column = attributes.get('ColumnRef')
        if (!selfClosing) open.push(name)
        text = ''
    }
    if (open.length > 0) throw new Error(`${file}: <${open.at(-1)}> is open`)
    if (listVersion === undefined) throw new Error(`${file}: no version`)
    return { version: listVersion, rows }
}

const symbols = '0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ'

/**
 * The key of a code, as `key()` of core/src/invoice/validate/codes.rs
 * computes it: four digits as their number, codes of one to three digits
 * and capital letters as base 37 (0 for no character) above 10,000.
 */
function key(code: string): number {
    if (/^\d{4}$/.test(code)) return Number(code)
    if (!/^[0-9A-Z]{1,3}$/.test(code))
        throw new Error(`The code ${code} does not fit a table`)
    let value = 0
    for (let index = 0; index < 3; index++)
        value =
            value * 37 +
            (index < code.length ? symbols.indexOf(code[index]!) + 1 : 0)
    return 10_000 + value
}

const archive = await installTool(
    codeLists,
    values.tools ?? defaultToolsDirectory,
)
const files = unzip(readFileSync(archive))

/** The rows of a file of the release, whose version it checks. */
function rowsOf(name: string): readonly Readonly<Record<string, string>>[] {
    const xml = files.get(`${name}.gc`)
    if (xml === undefined) throw new Error(`The release has no ${name}.gc`)
    const list = genericode(xml, `${name}.gc`)
    if (list.version !== version)
        throw new Error(
            `${name}.gc has version ${list.version}, not ${version}`,
        )
    return list.rows
}

/** The codes of a file with the additions and removals above. */
function codesOf(
    name: string,
    rows: readonly Readonly<Record<string, string>>[] = rowsOf(name),
): string[] {
    const codes = rows.map((row) => {
        const code = row.Code
        if (code === undefined || code === '' || /\s/.test(code))
            throw new Error(`${name}.gc has a row without a code`)
        return code
    })
    if (new Set(codes).size !== codes.length)
        throw new Error(`${name}.gc repeats a code`)
    for (const code of additions[name] ?? []) {
        if (codes.includes(code))
            throw new Error(`${name}.gc has ${code} now: remove the addition`)
        codes.push(code)
    }
    for (const code of removals[name] ?? []) {
        if (!codes.includes(code))
            throw new Error(`${name}.gc lacks ${code} now: remove the removal`)
        codes.splice(codes.indexOf(code), 1)
    }
    return codes
}

const documentTypes = rowsOf('1001')
for (const row of documentTypes)
    if (row.Remark !== 'Invoice' && row.Remark !== 'Credit Note')
        throw new Error(
            `1001.gc: ${row.Code} is neither invoice nor credit note`,
        )

let tableBytes = 0

/** A sorted table of keys: see `Table` in codes.rs. */
function table(name: string, title: string, codes: readonly string[]): string {
    const keys = codes.map(key).toSorted((a, b) => a - b)
    const heads: number[] = []
    const offsets: number[] = []
    const deltas: number[] = []
    let inBlock = 0
    keys.forEach((value, index) => {
        const delta = index === 0 ? 0 : value - keys[index - 1]!
        if (index > 0 && delta === 0) throw new Error(`${name} repeats a key`)
        // A gap that two bytes do not hold starts a block too.
        if (index === 0 || inBlock === BLOCK || delta >= 0x8000) {
            heads.push(value)
            offsets.push(deltas.length)
            inBlock = 1
            return
        }
        inBlock++
        if (delta < 0x80) deltas.push(delta)
        else deltas.push(0x80 | (delta >> 8), delta & 0xff)
    })
    if (deltas.length > 0xffff) throw new Error(`${name} is too long`)
    tableBytes += heads.length * 2 + offsets.length * 2 + deltas.length
    return `/// ${title}: ${keys.length} codes.
pub(super) static ${name}: Table = Table {
    heads: &[${heads.join(', ')}],
    offsets: &[${offsets.join(', ')}],
    deltas: &[${deltas.join(', ')}],
};`
}

/** Codes joined by spaces, for lists of longer codes. */
function joined(name: string, title: string, codes: readonly string[]): string {
    const text = codes.join(' ')
    if (!/^[\x21-\x7e ]*$/.test(text))
        throw new Error(`${name}: codes must be printable ASCII`)
    tableBytes += text.length
    return `/// ${title}, separated by spaces.\npub(super) static ${name}: &str = "${text}";`
}

const countries = codesOf('Country')
if (countries.includes(ciiCountries.added))
    throw new Error(`Country.gc has ${ciiCountries.added} now`)
if (!countries.includes(ciiCountries.removed))
    throw new Error(`Country.gc lacks ${ciiCountries.removed} now`)
const textSubjects = codesOf('Text')
for (const code of ublTextSubjectsMissing)
    if (!textSubjects.includes(code))
        throw new Error(`Text.gc lacks ${code} now`)

/** A single code. */
function oneCode(name: string, title: string, code: string): string {
    tableBytes += code.length
    return `/// ${title}.\npub(super) static ${name}: &str = "${code}";`
}

const vatex = codesOf('VATEX').map((code) => {
    if (!/^VATEX-[0-9A-Z-]+$/.test(code))
        throw new Error(`VATEX.gc: ${code} has another form`)
    return code.slice('VATEX-'.length)
})

const tables = [
    table(
        'DOCUMENT_TYPES',
        'UNTDID 1001, invoice and credit note type codes',
        codesOf('1001', documentTypes),
    ),
    table(
        'CREDIT_NOTE_TYPES',
        'The credit note type codes among them',
        codesOf(
            '1001',
            documentTypes.filter((row) => row.Remark === 'Credit Note'),
        ),
    ),
    table('CURRENCIES', 'ISO 4217 alpha-3', codesOf('Currency')),
    table(
        'REFERENCES',
        'UNTDID 1153, reference code qualifiers',
        codesOf('1153'),
    ),
    table('TEXT_SUBJECTS', 'UNTDID 4451, text subject codes', textSubjects),
    joined(
        'UBL_TEXT_SUBJECTS_MISSING',
        'The codes among them that UBL does not accept yet',
        ublTextSubjectsMissing,
    ),
    table('ICD', 'ISO 6523 ICD, identifier schemes', codesOf('ICD')),
    table(
        'ITEM_TYPES',
        'UNTDID 7143, item type identification codes',
        codesOf('Item'),
    ),
    table('COUNTRIES', 'ISO 3166-1 alpha-2', countries),
    oneCode(
        'CII_COUNTRY_ADDED',
        'The country code that CII accepts in place of `CII_COUNTRY_REMOVED`',
        ciiCountries.added,
    ),
    oneCode(
        'CII_COUNTRY_REMOVED',
        'The country code that CII does not accept yet',
        ciiCountries.removed,
    ),
    table(
        'PAYMENT_MEANS',
        'UNTDID 4461, payment means codes',
        codesOf('Payment'),
    ),
    table(
        'VAT_CATEGORIES',
        'UNTDID 5305, duty, tax or fee categories, with B',
        codesOf('5305'),
    ),
    table(
        'ALLOWANCE_REASONS',
        'UNTDID 5189, allowance reason codes',
        codesOf('Allowance'),
    ),
    table(
        'CHARGE_REASONS',
        'UNTDID 7161, special service description codes',
        codesOf('Charge'),
    ),
    table(
        'UNITS',
        'UN/ECE Recommendations 20 and 21, units of measure',
        codesOf('Unit'),
    ),
    table('EAS', 'Electronic address schemes', codesOf('EAS')),
    joined(
        'VATEX',
        'VAT exemption reason codes without the prefix VATEX-',
        vatex,
    ),
    joined('MIME', 'MIME types of attachments', codesOf('MIME')),
]

const text = `// Generated by scripts/generate-invoice-code-lists.ts from the code lists of
// EN 16931 of the European Commission, release ${version}:
// ${codeLists.url}
// © European Union, licensed under CC BY 4.0
// (https://creativecommons.org/licenses/by/4.0/). Changed: the codes only, in
// compact tables, with the changes that the generator lists to match the
// lists of the pinned KoSIT configuration. Do not edit.

use super::Table;

${tables.join('\n\n')}
`

// rustfmt of the crate's toolchain lays the tables out.
const formatted = spawnSync('rustfmt', ['--edition', '2024'], {
    cwd: new URL('../core/', import.meta.url),
    input: text,
    encoding: 'utf8',
})
if (formatted.status !== 0)
    throw new Error(`rustfmt failed: ${formatted.stderr || formatted.error}`)

writeOrCheck(
    new URL('../core/src/invoice/validate/codes/lists.rs', import.meta.url),
    formatted.stdout.replace(/\r\n/g, '\n'),
    values.check,
    'core/src/invoice/validate/codes/lists.rs is out of date: run bun scripts/generate-invoice-code-lists.ts',
)
console.log(`Code lists ${version}: ${tableBytes} bytes of tables`)
