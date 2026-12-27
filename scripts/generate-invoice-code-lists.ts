// Writes core/src/invoice/validate/codes/lists.rs: the code lists of
// EN 16931 that the validation of electronic invoices checks (BR-CL), from
// the genericode files of the European Commission. The ZIP of the files is
// pinned with its SHA-256 checksum and downloaded into the tools directory
// of the standards checks unless it is there. The unit codes also go to
// web/src/invoice/unit-codes.generated.ts, for `createInvoice()`. Run with
// `--check` to compare.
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
import { unitCodesModule } from './standards/unit-codes.ts'
import { writeOrCheck } from './unicode-data-generator.ts'

const source =
    'https://ec.europa.eu/digital-building-blocks/sites/download/attachments/467108974'

/** A release of the code lists of EN 16931 of the European Commission. */
function release(version: string, sha256: string): Tool {
    return {
        name: 'EN 16931 code lists of the European Commission',
        version,
        url: `${source}/digital-genericodes-${version}.zip`,
        sha256,
        file: `digital-genericodes-${version}.zip`,
    }
}

/**
 * The lists of the CEN validation artefacts 1.3.17, which check every
 * profile but XRechnung.
 */
const current = release(
    '2026-11-15',
    '679f7bd6b4656b0dc5da2566b79449e0269e7e4fd01394136d0fbd5c11f5d796',
)

/**
 * The lists of the CEN validation artefacts 1.3.16 of the pinned KoSIT
 * configuration, which check XRechnung. They are generated as their
 * differences from the current lists.
 */
const xrechnung = release(
    '2026-05-15',
    'b10ac254517f3173311498e200829483cdca3c11f4d8046820c72e53ced0c926',
)

type Codes = Readonly<Record<string, readonly string[]>>

/**
 * Codes that the artefacts of both versions accept beyond the Commission's
 * list. The validation follows the artefacts, since the Standards workflow
 * compares the two. A change that a list makes itself fails the
 * generation, so it is removed here.
 */
const additions: Codes = {
    // B, "transferred (VAT)": the split payment of Italy.
    '5305': ['B'],
}

/** Codes that only the artefacts 1.3.16 accept beyond their list. */
const xrechnungAdditions: Codes = {
    ...additions,
    // The dobra of São Tomé and Príncipe before its redenomination.
    Currency: ['STD'],
    // Electronic address schemes that the Commission had withdrawn.
    EAS: ['0219', '0220'],
}

/** Codes of their list that the artefacts 1.3.16 do not accept. */
const xrechnungRemovals: Codes = {
    // The dobra since its redenomination.
    Currency: ['STN'],
}

/**
 * The CII artefacts 1.3.16 check country codes (BR-CL-14, BR-CL-15,
 * BR-CO-09) against a list with AN, the former Netherlands Antilles, in
 * place of SS, South Sudan.
 */
const xrechnungCiiCountries = { added: ['AN'], removed: ['SS'] } as const

/**
 * The UBL artefacts 1.3.16 check the subject codes of notes (BR-CL-08)
 * against an older UNTDID 4451 without these codes.
 */
const xrechnungUblTextSubjectsMissing = [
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

function localName(name: string) {
    return name.slice(name.indexOf(':') + 1)
}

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

type Row = Readonly<Record<string, string>>

/** The rows of a file of a release, whose version it checks. */
type Release = (name: string) => readonly Row[]

async function openRelease(tool: Tool): Promise<Release> {
    const archive = await installTool(
        tool,
        values.tools ?? defaultToolsDirectory,
    )
    const files = unzip(readFileSync(archive))
    return (name) => {
        const xml = files.get(`${name}.gc`)
        if (xml === undefined) throw new Error(`The release has no ${name}.gc`)
        const list = genericode(xml, `${name}.gc`)
        if (list.version !== tool.version)
            throw new Error(
                `${name}.gc has version ${list.version}, not ${tool.version}`,
            )
        return list.rows
    }
}

const [currentRows, xrechnungRows] = await Promise.all([
    openRelease(current),
    openRelease(xrechnung),
])

/** The codes of the rows of a file, with those added and removed. */
function codesIn(
    name: string,
    rows: readonly Row[],
    added: Codes,
    removed: Codes = {},
): string[] {
    const list = rows.map((row) => {
        const code = row.Code
        if (code === undefined || code === '' || /\s/.test(code))
            throw new Error(`${name}.gc has a row without a code`)
        return code
    })
    if (new Set(list).size !== list.length)
        throw new Error(`${name}.gc repeats a code`)
    for (const code of added[name] ?? []) {
        if (list.includes(code))
            throw new Error(`${name}.gc has ${code} now: remove the addition`)
        list.push(code)
    }
    for (const code of removed[name] ?? []) {
        if (!list.includes(code))
            throw new Error(`${name}.gc lacks ${code} now: remove the removal`)
        list.splice(list.indexOf(code), 1)
    }
    return list
}

/** The lists whose codes of 1.3.16 differ, with a name for `Changes`. */
const changed: Readonly<Record<string, string>> = {
    Currency: 'CURRENCIES',
    ICD: 'ICD',
    EAS: 'EAS',
    VATEX: 'VATEX',
}

interface Difference {
    readonly added: readonly string[]
    readonly removed: readonly string[]
}

const differences = new Map<string, Difference>()

/**
 * The current codes of a file. Keeps how those of 1.3.16 differ, which
 * only the lists of `changed` may.
 */
function codesOf(
    name: string,
    keep: (row: Row) => boolean = () => true,
): string[] {
    const now = codesIn(name, currentRows(name).filter(keep), additions)
    const before = codesIn(
        name,
        xrechnungRows(name).filter(keep),
        xrechnungAdditions,
        xrechnungRemovals,
    )
    const difference = {
        added: before.filter((code) => !now.includes(code)),
        removed: now.filter((code) => !before.includes(code)),
    }
    const same = difference.added.length + difference.removed.length === 0
    if (same === name in changed)
        throw new Error(
            `${name}.gc ${same ? 'no longer differs' : 'differs'} between ${xrechnung.version} and ${current.version}: update the changed lists`,
        )
    if (!same) differences.set(name, difference)
    return now
}

for (const row of [...currentRows('1001'), ...xrechnungRows('1001')])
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

/** The codes that 1.3.16 adds to a list and removes from it. */
function changes(
    name: string,
    title: string,
    { added, removed }: Difference,
): string {
    function joinedCodes(list: readonly string[]) {
        const text = list.toSorted().join(' ')
        if (!/^[\x21-\x7e ]*$/.test(text))
            throw new Error(`${name}: codes must be printable ASCII`)
        tableBytes += text.length
        return text
    }
    return `/// ${title}.\npub(super) static ${name}_1_3_16: Changes = Changes { added: "${joinedCodes(added)}", removed: "${joinedCodes(removed)}" };`
}

const countries = codesOf('Country')
const textSubjects = codesOf('Text')
for (const [list, added, removed] of [
    [countries, xrechnungCiiCountries.added, xrechnungCiiCountries.removed],
    [textSubjects, [], xrechnungUblTextSubjectsMissing],
] as const) {
    for (const code of added)
        if (list.includes(code)) throw new Error(`A list has ${code} now`)
    for (const code of removed)
        if (!list.includes(code)) throw new Error(`A list lacks ${code} now`)
}

function vatexCode(code: string) {
    if (!/^VATEX-[0-9A-Z/-]+$/.test(code))
        throw new Error(`VATEX.gc: ${code} has another form`)
    return code.slice('VATEX-'.length)
}

const unitCodes = codesOf('Unit')

const tables = [
    table(
        'DOCUMENT_TYPES',
        'UNTDID 1001, invoice and credit note type codes',
        codesOf('1001'),
    ),
    table(
        'CREDIT_NOTE_TYPES',
        'The credit note type codes among them',
        codesOf('1001', (row) => row.Remark === 'Credit Note'),
    ),
    table('CURRENCIES', 'ISO 4217 alpha-3', codesOf('Currency')),
    table(
        'REFERENCES',
        'UNTDID 1153, reference code qualifiers',
        codesOf('1153'),
    ),
    table('TEXT_SUBJECTS', 'UNTDID 4451, text subject codes', textSubjects),
    table('ICD', 'ISO 6523 ICD, identifier schemes', codesOf('ICD')),
    table(
        'ITEM_TYPES',
        'UNTDID 7143, item type identification codes',
        codesOf('Item'),
    ),
    table('COUNTRIES', 'ISO 3166-1 alpha-2', countries),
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
        unitCodes,
    ),
    table('EAS', 'Electronic address schemes', codesOf('EAS')),
    joined(
        'VATEX',
        'VAT exemption reason codes without the prefix VATEX-',
        codesOf('VATEX').map(vatexCode),
    ),
    joined('MIME', 'MIME types of attachments', codesOf('MIME')),
    changes(
        'CII_COUNTRIES',
        'ISO 3166-1 alpha-2 in CII',
        xrechnungCiiCountries,
    ),
    changes('UBL_TEXT_SUBJECTS', 'UNTDID 4451 in UBL', {
        added: [],
        removed: xrechnungUblTextSubjectsMissing,
    }),
]
for (const [name, constant] of Object.entries(changed)) {
    const { added, removed } = differences.get(name)!
    const form = name === 'VATEX' ? vatexCode : (code: string) => code
    tables.push(
        changes(constant, `\`${constant}\``, {
            added: added.map(form),
            removed: removed.map(form),
        }),
    )
}

const text = `// Generated by scripts/generate-invoice-code-lists.ts from the code lists of
// EN 16931 of the European Commission, release ${current.version}:
// ${current.url}
// and release ${xrechnung.version}, whose differences are the changes 1.3.16:
// ${xrechnung.url}
// © European Union, licensed under CC BY 4.0
// (https://creativecommons.org/licenses/by/4.0/). Changed: the codes only, in
// compact tables, with the changes that the generator lists to match the
// lists of the CEN validation artefacts 1.3.17 and 1.3.16. Do not edit.

use super::{Changes, Table};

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
writeOrCheck(
    new URL('../web/src/invoice/unit-codes.generated.ts', import.meta.url),
    unitCodesModule(unitCodes, current),
    values.check,
    'web/src/invoice/unit-codes.generated.ts is out of date: run bun scripts/generate-invoice-code-lists.ts',
)
console.log(
    `Code lists ${current.version} and ${xrechnung.version}: ${tableBytes} bytes of tables`,
)
