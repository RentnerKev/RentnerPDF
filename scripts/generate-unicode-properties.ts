import { createHash } from 'node:crypto'
import { mkdirSync, readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

import { compactProperty } from './unicode-table.ts'

const version = '18.0.0'
const archive = `https://www.unicode.org/Public/${version}/ucd/UCD.zip`
const sources = {
    'Scripts.txt':
        '0071fd81b6aeae25f6e8bce8efec3066a6476a91b49bdb2f52dc76e817862a6a',
    'PropertyValueAliases.txt':
        '06c4c8eaf7b0bf34abe73b113da1215bd784ac254d4c223600b90267caa4bbbd',
    'extracted/DerivedGeneralCategory.txt':
        'd6b151d2d40ee9b1876d26f417980f45ffae47b6055ccf7203cb31f07a030f94',
    'extracted/DerivedBidiClass.txt':
        'd9e23222522551348ea1ccfbb4f62efbf98982afb95840f8959c08ed992c5607',
    'BidiBrackets.txt':
        '4b3b62e4a14b84ee752808c810c602534921c09a4a1bf78cfbee566d66c125b3',
    'BidiMirroring.txt':
        'cd54810ebf52f0e61a730c8b9cb25975de6c85f6d788a559b416afd548923fd6',
    'DerivedCoreProperties.txt':
        '09c928886a178fcafd93c29e4bd59073a058e5a100b716d425cb563ab50f68c9',
    'emoji/emoji-data.txt':
        '80d00f8e616a0ef27fd6b8de3b758c06383b5d917e2977709578e68baf733bf1',
    'PropList.txt':
        'f438f532e8737bb8a2702126cdf9c4af5e357c58c7acf9d9eb2fc7c1a1d955d6',
    'VerticalOrientation.txt':
        '0803e09669d7aa7137de678e55b848bd418c6632694fa1b05f0b40941103c748',
} as const

// ICU4X 2.4 also accepted these locale script tags in the v1 font fallback API.
const localeScriptTags = [
    'Afak',
    'Aran',
    'Blis',
    'Cirt',
    'Cyrs',
    'Egyd',
    'Egyh',
    'Geok',
    'Hanb',
    'Hans',
    'Hant',
    'Hntl',
    'Inds',
    'Jamo',
    'Jpan',
    'Kore',
    'Kpel',
    'Latf',
    'Latg',
    'Loma',
    'Maya',
    'Moon',
    'Nkgb',
    'Phlv',
    'Roro',
    'Sara',
    'Syre',
    'Syrj',
    'Syrn',
    'Teng',
    'Visp',
    'Wole',
    'Zmth',
    'Zsye',
    'Zsym',
    'Zxxx',
]

type Row = [string, string, ...string[]]

const args = Bun.argv.slice(2)
if (args.length > 1 || (args.length === 1 && args[0] !== '--check'))
    throw new Error(
        'Usage: bun --no-env-file scripts/generate-unicode-properties.ts [--check]',
    )

const directory = Bun.env.RENTNERPDF_UCD_DIR
if (!directory)
    throw new Error(
        `Set RENTNERPDF_UCD_DIR to the directory extracted from ${archive}`,
    )

const readSource = (name: keyof typeof sources): string => {
    const bytes = readFileSync(join(directory, name))
    const digest = createHash('sha256').update(bytes).digest('hex')
    if (digest !== sources[name])
        throw new Error(`UCD checksum mismatch for ${name}`)
    return new TextDecoder().decode(bytes)
}

const records = (source: string): Row[] => {
    const rows: Row[] = []
    for (const line of source.split('\n')) {
        const data = line.split('#', 1)[0]?.trim()
        if (!data) continue
        const [key, value, ...rest] = data
            .split(';')
            .map((field) => field.trim())
        if (!key || !value) throw new Error(`Incomplete UCD record ${data}`)
        rows.push([key, value, ...rest])
    }
    return rows
}

const point = (text: string): number => {
    const value = Number.parseInt(text, 16)
    if (!/^[0-9A-F]{4,6}$/.test(text) || value > 0x10ffff)
        throw new Error(`Invalid code point ${text}`)
    return value
}

const range = (text: string): [number, number] => {
    const [start = '', end = start] = text.split('..')
    const low = point(start)
    const high = point(end)
    if (low > high) throw new Error(`Reversed UCD range ${text}`)
    return [low, high]
}

const hex = (value: number): string =>
    `0x${value.toString(16).toUpperCase().padStart(4, '0')}`

const names = (aliases: Row[], property: string): Map<string, string> => {
    const result = new Map<string, string>()
    for (const [key, short, ...rest] of aliases) {
        if (key !== property) continue
        for (const alias of [short, ...rest]) result.set(alias, short)
    }
    return result
}

const shortName = (aliases: Map<string, string>, name: string): string => {
    const short = aliases.get(name)
    if (!short) throw new Error(`Missing UCD alias for ${name}`)
    return short
}

// Apply the @missing ranges in file order before writing explicit records.
const values = (
    source: string,
    fallback: string,
    expression: (name: string) => string,
): string[] => {
    const initial = expression(fallback)
    const table = Array.from({ length: 0x110000 }, () => initial)
    const defaults = source
        .split('\n')
        .filter((line) => line.startsWith('# @missing:'))
        .map((line) => line.slice('# @missing:'.length))
        .join('\n')
    for (const [span, value] of [...records(defaults), ...records(source)]) {
        const [low, high] = range(span)
        table.fill(expression(value), low, high + 1)
    }
    return table
}

const starts = (table: string[]): string[] =>
    table.flatMap((value, index) =>
        index === 0 || value !== table[index - 1]
            ? [`(${hex(index)}, ${value})`]
            : [],
    )

const binaryRanges = (source: string, property: string): string[] => {
    const ranges = records(source)
        .filter(([, value]) => value === property)
        .map(([span]) => range(span))
        .toSorted(([left], [right]) => left - right)
    const merged: [number, number][] = []
    for (const [low, high] of ranges) {
        const previous = merged.at(-1)
        if (previous && low <= previous[1] + 1)
            previous[1] = Math.max(previous[1], high)
        else merged.push([low, high])
    }
    if (merged.length === 0) throw new Error(`Missing UCD property ${property}`)
    return merged.map(([low, high]) => `(${hex(low)}, ${hex(high)})`)
}

const points = (source: string, expression: (row: Row) => string): string[] =>
    records(source)
        .map((row) => ({ code: point(row[0]), value: expression(row) }))
        .toSorted((left, right) => left.code - right.code)
        .map(({ code, value }) => `(${hex(code)}, ${value})`)

const category = (value: string): string => {
    switch (value) {
        case 'Lo':
            return 'Category::OtherLetter'
        case 'Mn':
            return 'Category::NonspacingMark'
        case 'Mc':
        case 'Me':
            return 'Category::OtherMark'
        default:
            return 'Category::Other'
    }
}

const bracket = ([code, , kind]: Row): string => {
    if (kind === 'o') return 'BracketType::Open'
    if (kind === 'c') return 'BracketType::Close'
    throw new Error(`Invalid bracket type for ${code}`)
}

const constant = (name: string, type: string, entries: string[]): string =>
    `#[rustfmt::skip]\npub(super) const ${name}: &[${type}] = &[\n    ${entries.join(',\n    ')},\n];`

const indexed = (name: string, type: string, table: string[]): string => {
    const palette = [...new Set(table)]
    if (palette.length > 256)
        throw new Error(`Unicode property ${name} has more than 256 values`)
    const indexes = new Map(palette.map((value, index) => [value, index]))
    const codes = Uint8Array.from(table, (value) => {
        const index = indexes.get(value)
        if (index === undefined)
            throw new Error(`Missing palette value for ${name}`)
        return index
    })
    return [
        `#[rustfmt::skip]\npub(super) static ${name}: Property = ${compactProperty(codes)};`,
        constant(`${name}_VALUES`, type, palette),
    ].join('\n\n')
}

function assertBinaryRange(
    source: string,
    property: string,
    expected: string,
): void {
    const actual = binaryRanges(source, property)
    if (actual.length !== 1 || actual[0] !== expected)
        throw new Error(`Unicode fast path for ${property} differs from UCD`)
}

const [
    aliasesSource,
    scriptSource,
    categorySource,
    bidiSource,
    bracketSource,
    mirrorSource,
    coreSource,
    emojiSource,
    listSource,
    verticalSource,
] = [
    readSource('PropertyValueAliases.txt'),
    readSource('Scripts.txt'),
    readSource('extracted/DerivedGeneralCategory.txt'),
    readSource('extracted/DerivedBidiClass.txt'),
    readSource('BidiBrackets.txt'),
    readSource('BidiMirroring.txt'),
    readSource('DerivedCoreProperties.txt'),
    readSource('emoji/emoji-data.txt'),
    readSource('PropList.txt'),
    readSource('VerticalOrientation.txt'),
]

const aliases = records(aliasesSource)
const scripts = names(aliases, 'sc')
const scriptValues = values(
    scriptSource,
    'Unknown',
    (name) => `*b"${shortName(scripts, name)}"`,
)
const scriptAliases = new Map(
    [...scripts].filter(([alias]) => /^[A-Za-z]{4}$/.test(alias)),
)
for (const tag of localeScriptTags) scriptAliases.set(tag, tag)
const shortScripts = [...scriptAliases.keys()]
    .toSorted()
    .map((tag) => `(*b"${tag}", "${shortName(scriptAliases, tag)}")`)
const bidi = names(aliases, 'bc')
const bidiValues = values(
    bidiSource,
    'L',
    (name) => `Class::${shortName(bidi, name)}`,
)
const categoryValues = values(categorySource, 'Cn', category)
const uprightValues = values(verticalSource, 'R', (value) =>
    String(value === 'U' || value === 'Tu'),
)
const emojiPresentation = binaryRanges(emojiSource, 'Emoji_Presentation')
if (
    scriptValues.slice(0, 128).some((value, code) => {
        const latin = /[a-z]/i.test(String.fromCharCode(code))
        return value !== (latin ? '*b"Latn"' : '*b"Zyyy"')
    }) ||
    categoryValues.slice(0, 128).some((value) => value !== 'Category::Other') ||
    uprightValues.slice(0, 128).some((value) => value === 'true') ||
    !emojiPresentation[0]?.startsWith('(0x231A, ')
)
    throw new Error('Unicode ASCII fast paths differ from UCD')
assertBinaryRange(emojiSource, 'Emoji_Modifier', '(0x1F3FB, 0x1F3FF)')
assertBinaryRange(listSource, 'Regional_Indicator', '(0x1F1E6, 0x1F1FF)')

const output = new URL(
    '../core/crates/rentnerpdf/src/text/unicode/tables.rs',
    import.meta.url,
)
const data = [
    `// Generated from Unicode ${version} character data (Unicode-3.0, see THIRD_PARTY_NOTICES.md).`,
    '// Set RENTNERPDF_UCD_DIR to the extracted UCD directory.',
    '// Regenerate with bun --no-env-file scripts/generate-unicode-properties.ts.',
    '',
    'use super::{BracketType, Category, Class, Property, ScriptTag};',
    '',
    indexed('SCRIPTS', 'ScriptTag', scriptValues),
    '',
    constant('SCRIPT_ALIASES', '(ScriptTag, &str)', shortScripts),
    '',
    indexed('CATEGORIES', 'Category', categoryValues),
    '',
    indexed('BIDI_CLASSES', 'Class', bidiValues),
    '',
    constant(
        'BRACKET_TYPES',
        '(u32, BracketType)',
        points(bracketSource, bracket),
    ),
    '',
    constant(
        'MIRRORING_GLYPHS',
        '(u32, u32)',
        points(mirrorSource, ([, mirror]) => hex(point(mirror))),
    ),
    '',
    constant(
        'DEFAULT_IGNORABLE',
        '(u32, u32)',
        binaryRanges(coreSource, 'Default_Ignorable_Code_Point'),
    ),
    '',
    constant('EMOJI_PRESENTATION', '(u32, u32)', emojiPresentation),
    '',
    constant('UPRIGHT_VERTICAL', '(u32, bool)', starts(uprightValues)),
    '',
].join('\n')

if (args[0] === '--check') {
    if (readFileSync(output, 'utf8').replace(/\r\n/g, '\n') !== data)
        throw new Error('Generated Unicode tables differ')
} else {
    mkdirSync(new URL('.', output), { recursive: true })
    writeFileSync(output, data)
}
