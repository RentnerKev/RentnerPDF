import { mkdirSync } from 'node:fs'

import {
    checkMode,
    readChecksummed,
    writeOrCheck,
} from './unicode-data-generator.ts'
import { compactProperty } from './unicode-table.ts'
import { useCategories } from './use-categories.ts'

const checksums = {
    'UnicodeData.txt':
        '0736451de439ae7baf1425136617da495e09ee5afbe6e394374db7009ea08950',
    'DerivedNormalizationProps.txt':
        '98ac7f67d985fe781e317f6182e885e94cabb0c314769e6dd73e48b226931ccd',
    'extracted/DerivedJoiningType.txt':
        'e2408ff2c92b175b0f7bf62c989bbb54c7b077528fe31f8d69b96fa09e7d61ed',
    'IndicSyllabicCategory.txt':
        'a2b3aacf6b3e7bad4ca351ef985d9543825e20280ff280c25f646d9bc4ce304c',
    'IndicPositionalCategory.txt':
        'c9ad44d267c317ee0e1ec66cbd4d15033c2964f905d11fc8905915f9a5a9ae52',
    'ArabicShaping.txt':
        '8ccde4ebd070500a68e8bcb9d5514522fb0bebe57b9ebad3ff925b8e1e669f83',
    'DerivedCoreProperties.txt':
        '09c928886a178fcafd93c29e4bd59073a058e5a100b716d425cb563ab50f68c9',
    'Scripts.txt':
        '0071fd81b6aeae25f6e8bce8efec3066a6476a91b49bdb2f52dc76e817862a6a',
} as const

// Microsoft's overrides for the Universal Shaping Engine, from src/ms-use of
// HarfBuzz at this commit.
const overridesCommit = 'cdbe72ca8bf2c077e91ae10c4e428e1183d7d5ec'
const overrideChecksums = {
    'IndicSyllabicCategory-Additional.txt':
        'b9472e3e72d5fba8cb3f2e0578e73012aaae786db25779de0f1a5a5ab69b84a6',
    'IndicPositionalCategory-Additional.txt':
        '2baa1c1efe5a5f108c304b1e27d0d97864c806764eb2b0a1bd91db80ae26b5b8',
} as const

const check = checkMode('generate-shaping-data.ts')
const directory = Bun.env.RENTNERPDF_UCD_DIR
if (!directory) throw new Error('Set RENTNERPDF_UCD_DIR to Unicode 18.0.0 UCD')
const overridesDirectory = Bun.env.RENTNERPDF_MS_USE_DIR
if (!overridesDirectory)
    throw new Error(
        'Set RENTNERPDF_MS_USE_DIR to src/ms-use of HarfBuzz ' +
            overridesCommit,
    )

function sources(name: keyof typeof checksums): string {
    return readChecksummed(
        directory!,
        name,
        checksums[name],
        'UCD checksum mismatch for ' + name,
    ).toString('utf8')
}

function overrides(name: keyof typeof overrideChecksums): string {
    return readChecksummed(
        overridesDirectory!,
        name,
        overrideChecksums[name],
        'HarfBuzz checksum mismatch for ' + name,
    ).toString('utf8')
}

function* records(source: string): Iterable<[string, string]> {
    for (const line of source.split('\n')) {
        const [range, value] = (line.split('#', 1)[0] ?? '')
            .split(';')
            .map((field) => field.trim())
        if (range && value) yield [range, value]
    }
}

function scalar(value: string): number {
    if (!/^[0-9A-F]{4,6}$/.test(value))
        throw new Error('Invalid UCD scalar ' + value)
    const result = Number.parseInt(value, 16)
    if (result > 0x10ffff) throw new Error('Out-of-range UCD scalar ' + value)
    return result
}

function assign(values: Uint8Array, range: string, value: number) {
    const [start = '', end = start] = range.split('..')
    values.fill(value, scalar(start), scalar(end) + 1)
}

const width = 0x110000
const excluded = new Uint8Array(width)
for (const [range, property] of records(
    sources('DerivedNormalizationProps.txt'),
)) {
    if (property === 'Full_Composition_Exclusion') assign(excluded, range, 1)
}
const combining = new Uint8Array(width)
const decompositions: [number, number, number][] = []
const compositions: [number, number, number][] = []
for (const line of sources('UnicodeData.txt').trimEnd().split('\n')) {
    const [code = '', , , order = '', , decomposition = ''] = line.split(';')
    const point = scalar(code)
    combining[point] = Number(order)
    if (!decomposition || decomposition.startsWith('<')) continue
    const codePoints = decomposition.split(' ').map(scalar)
    const [first, second = 0] = codePoints
    if (first === undefined || codePoints.length > 2)
        throw new Error('Unexpected canonical decomposition ' + decomposition)
    decompositions.push([point, first, second])
    if (second && !excluded[point]) compositions.push([first, second, point])
}
compositions.sort((a, b) => a[0] - b[0] || a[1] - b[1])

// Keep the properties needed by the shaping rules, rather than duplicating
// the full character database in a second set of tables.
const joining = new Uint8Array(width)
for (const [range, kind] of records(
    sources('extracted/DerivedJoiningType.txt'),
)) {
    assign(joining, range, 'URLDCT'.indexOf(kind))
}
const syllabic = new Uint8Array(width)
const indic = [
    [],
    [
        'Consonant',
        'Consonant_Dead',
        'Consonant_Head_Letter',
        'Consonant_Placeholder',
    ],
    ['Vowel_Independent', 'Vowel'],
    ['Virama', 'Invisible_Stacker', 'Pure_Killer'],
    ['Vowel_Dependent'],
    ['Nukta'],
    [
        'Bindu',
        'Visarga',
        'Gemination_Mark',
        'Syllable_Modifier',
        'Tone_Mark',
        'Cantillation_Mark',
    ],
    ['Consonant_Medial', 'Consonant_Subjoined'],
    ['Consonant_Preceding_Repha', 'Consonant_Prefixed'],
    ['Register_Shifter'],
]
for (const [range, property] of records(sources('IndicSyllabicCategory.txt'))) {
    const group = indic.findIndex((categories) => categories.includes(property))
    if (group > 0) assign(syllabic, range, group)
}
const positional = new Uint8Array(width)
for (const [range, property] of records(
    sources('IndicPositionalCategory.txt'),
)) {
    if (property.split('_And_').includes('Left')) assign(positional, range, 1)
}

const universal = useCategories(
    {
        syllabic: sources('IndicSyllabicCategory.txt'),
        positional: sources('IndicPositionalCategory.txt'),
        arabicShaping: sources('ArabicShaping.txt'),
        coreProperties: sources('DerivedCoreProperties.txt'),
        unicodeData: sources('UnicodeData.txt'),
        scripts: sources('Scripts.txt'),
        syllabicOverrides: overrides('IndicSyllabicCategory-Additional.txt'),
        positionalOverrides: overrides(
            'IndicPositionalCategory-Additional.txt',
        ),
    },
    width,
)

const properties = [
    ['COMBINING_CLASS', combining],
    ['JOINING_TYPE', joining],
    ['SYLLABIC', syllabic],
    ['POSITIONAL', positional],
    ['USE_CATEGORY', universal],
] as const
function hex(code: number) {
    return '0x' + code.toString(16)
}
function rows(items: [number, number, number][]) {
    return items
        .map((item) => '    (' + item.map(hex).join(', ') + '),')
        .join('\n')
}
const code = [
    '// Generated by scripts/generate-shaping-data.ts from Unicode 18.0.0 and',
    "// HarfBuzz's overrides for the Universal Shaping Engine.",
    '// See THIRD_PARTY_NOTICES.md for the licenses of the Unicode data and HarfBuzz.',
    '',
    'use super::Property;',
    '',
    ...properties.map(
        ([name, values]) =>
            '#[rustfmt::skip]\npub(super) const ' +
            name +
            ': Property = ' +
            compactProperty(values) +
            ';\n',
    ),
    '#[rustfmt::skip]',
    'pub(super) const DECOMPOSITIONS: &[(u32, u32, u32)] = &[',
    rows(decompositions),
    '];',
    '',
    '#[rustfmt::skip]',
    'pub(super) const COMPOSITIONS: &[(u32, u32, u32)] = &[',
    rows(compositions),
    '];',
    '',
].join('\n')

const output = new URL(
    '../core/src/text/shaper/unicode_data.rs',
    import.meta.url,
)
if (!check) mkdirSync(new URL('.', output), { recursive: true })
writeOrCheck(output, code, check, 'Generated shaping data differs')
