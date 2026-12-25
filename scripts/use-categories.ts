// The categories of the Universal Shaping Engine, derived like
// src/gen-use-table.py of HarfBuzz at commit
// ce1ecd7c08210383bd5f92da0374418db27c2a6c derives them, from the UCD and
// Microsoft's overrides in HarfBuzz's src/ms-use. HarfRust 0.16.2, which the
// differential tests compare with, has the same table.

/** The text of the source files, by their names in the UCD and src/ms-use. */
export interface UseSources {
    readonly syllabic: string
    readonly positional: string
    readonly arabicShaping: string
    readonly coreProperties: string
    readonly unicodeData: string
    readonly scripts: string
    readonly syllabicOverrides: string
    readonly positionalOverrides: string
}

/**
 * The numbers of the categories, which are HarfBuzz's and which
 * core/src/text/shaper/universal.rs names.
 */
const numbers: Readonly<Record<string, number>> = {
    O: 0,
    B: 1,
    N: 4,
    GB: 5,
    CGJ: 6,
    SUB: 11,
    H: 12,
    HN: 13,
    ZWNJ: 14,
    WJ: 16,
    R: 18,
    VPre: 22,
    VMPre: 23,
    FAbv: 24,
    FBlw: 25,
    FPst: 26,
    MAbv: 27,
    MBlw: 28,
    MPst: 29,
    MPre: 30,
    CMAbv: 31,
    CMBlw: 32,
    VAbv: 33,
    VBlw: 34,
    VPst: 35,
    VMAbv: 37,
    VMBlw: 38,
    VMPst: 39,
    SMAbv: 41,
    SMBlw: 42,
    CS: 43,
    IS: 44,
    FMAbv: 45,
    FMBlw: 46,
    FMPst: 47,
    Sk: 48,
    G: 49,
    J: 50,
    SB: 51,
    SE: 52,
    HVM: 53,
    HM: 54,
    HR: 55,
    RK: 56,
    SP: 57,
}

/** Scripts that HarfBuzz shapes with other shapers, which get no category. */
const disabledScripts = new Set([
    'Arabic',
    'Lao',
    'Samaritan',
    'Syriac',
    'Thai',
])

/** The generic bases that Unicode gives no Indic properties. */
const genericBases = new Set([0x2015, 0x2022, 0x25fb, 0x25fc, 0x25fd, 0x25fe])

/** Default ignorables that are fillers, not word joiners. */
const fillers = new Set([
    0x115f, 0x1160, 0x3164, 0xffa0, 0x1bca0, 0x1bca1, 0x1bca2, 0x1bca3,
])

interface Character {
    readonly code: number
    readonly syllabic: string
    readonly general: string
    readonly ignorable: boolean
    readonly joining: string
}

type Rule = (character: Character) => boolean

function isBase({ syllabic, general, joining }: Character): boolean {
    return (
        [
            'Number',
            'Consonant',
            'Consonant_Head_Letter',
            'Tone_Letter',
            'Vowel_Independent',
        ].includes(syllabic) ||
        (['C', 'D', 'L', 'R'].includes(joining) && syllabic !== 'Joiner') ||
        (general === 'Lo' &&
            [
                'Avagraha',
                'Bindu',
                'Consonant_Final',
                'Consonant_Medial',
                'Consonant_Subjoined',
                'Vowel',
                'Vowel_Dependent',
            ].includes(syllabic))
    )
}
function isGenericBase({ code, syllabic }: Character): boolean {
    return syllabic === 'Consonant_Placeholder' || genericBases.has(code)
}
function isJoiner({ syllabic, general, ignorable }: Character): boolean {
    return (
        syllabic === 'Joiner' ||
        (ignorable && ['Mc', 'Me', 'Mn'].includes(general))
    )
}
function isHalantOrVowelModifier({ code }: Character): boolean {
    return code === 0x0dca
}
function isSakot({ code }: Character): boolean {
    return code === 0x1a60
}
function isSpace(character: Character): boolean {
    return character.general === 'Zs' && !isGenericBase(character)
}
function isSymbolModifier({ syllabic }: Character): boolean {
    return syllabic === 'Symbol_Modifier'
}
function isWordJoiner(character: Character): boolean {
    return (
        (character.ignorable &&
            !fillers.has(character.code) &&
            character.syllabic === 'Other' &&
            !isJoiner(character)) ||
        character.general === 'Cn'
    )
}
function is(...values: string[]): Rule {
    return ({ syllabic }) => values.includes(syllabic)
}

/** The rules of gen-use-table.py, of which exactly one applies. */
const rules: [string, Rule][] = [
    ['B', isBase],
    ['N', is('Brahmi_Joining_Number')],
    ['GB', isGenericBase],
    ['CGJ', isJoiner],
    [
        'F',
        ({ syllabic, general }) =>
            (syllabic === 'Consonant_Final' && general !== 'Lo') ||
            syllabic === 'Consonant_Succeeding_Repha',
    ],
    ['FM', is('Syllable_Modifier')],
    [
        'M',
        ({ syllabic, general }) =>
            (syllabic === 'Consonant_Medial' && general !== 'Lo') ||
            syllabic === 'Consonant_Initial_Postfixed',
    ],
    ['CM', is('Nukta', 'Gemination_Mark', 'Consonant_Killer')],
    [
        'SUB',
        ({ syllabic, general }) =>
            syllabic === 'Consonant_Subjoined' && general !== 'Lo',
    ],
    ['CS', is('Consonant_With_Stacker')],
    [
        'H',
        (character) =>
            character.syllabic === 'Virama' &&
            !isHalantOrVowelModifier(character),
    ],
    ['HVM', isHalantOrVowelModifier],
    ['HN', is('Number_Joiner')],
    [
        'IS',
        (character) =>
            character.syllabic === 'Invisible_Stacker' && !isSakot(character),
    ],
    ['G', is('Hieroglyph')],
    ['HM', is('Hieroglyph_Modifier')],
    ['HR', is('Hieroglyph_Mirror')],
    ['J', is('Hieroglyph_Joiner')],
    ['SB', is('Hieroglyph_Mark_Begin', 'Hieroglyph_Segment_Begin')],
    ['SE', is('Hieroglyph_Mark_End', 'Hieroglyph_Segment_End')],
    ['ZWNJ', is('Non_Joiner')],
    [
        'O',
        (character) =>
            (character.general === 'Po' ||
                [
                    'Consonant_Dead',
                    'Joiner',
                    'Modifying_Letter',
                    'Other',
                ].includes(character.syllabic)) &&
            ![
                isBase,
                isGenericBase,
                isJoiner,
                isSpace,
                isSymbolModifier,
                isWordJoiner,
            ].some((rule) => rule(character)),
    ],
    ['SP', isSpace],
    ['RK', is('Reordering_Killer')],
    ['R', is('Consonant_Preceding_Repha', 'Consonant_Prefixed')],
    ['Sk', isSakot],
    ['SM', isSymbolModifier],
    [
        'V',
        ({ syllabic, general }) =>
            syllabic === 'Pure_Killer' ||
            (general !== 'Lo' &&
                ['Vowel', 'Vowel_Dependent'].includes(syllabic)),
    ],
    [
        'VM',
        ({ syllabic, general }) =>
            [
                'Tone_Mark',
                'Cantillation_Mark',
                'Register_Shifter',
                'Visarga',
            ].includes(syllabic) ||
            (general !== 'Lo' && syllabic === 'Bindu'),
    ],
    ['WJ', isWordJoiner],
]

/** The positions that some categories add to their names. */
const positions: Readonly<Record<string, Readonly<Record<string, string[]>>>> =
    {
        F: { Abv: ['Top'], Blw: ['Bottom'], Pst: ['Right'] },
        M: {
            Abv: ['Top'],
            Blw: ['Bottom', 'Bottom_And_Left', 'Bottom_And_Right'],
            Pst: ['Right'],
            Pre: ['Left', 'Top_And_Bottom_And_Left'],
        },
        CM: { Abv: ['Top'], Blw: ['Bottom', 'Overstruck'] },
        V: {
            Abv: [
                'Top',
                'Top_And_Bottom',
                'Top_And_Bottom_And_Right',
                'Top_And_Right',
            ],
            Blw: ['Bottom', 'Overstruck', 'Bottom_And_Right'],
            Pst: ['Right'],
            Pre: [
                'Left',
                'Top_And_Left',
                'Top_And_Left_And_Right',
                'Left_And_Right',
            ],
        },
        VM: {
            Abv: ['Top'],
            Blw: ['Bottom', 'Overstruck'],
            Pst: ['Right'],
            Pre: ['Left'],
        },
        SM: { Abv: ['Top'], Blw: ['Bottom'] },
        FM: { Abv: ['Top'], Blw: ['Bottom'], Pst: ['Not_Applicable'] },
    }

/** Categories that take no position, although their characters have one. */
const unpositioned = new Set([
    'H',
    'HM',
    'HR',
    'HVM',
    'IS',
    'B',
    'R',
    'RK',
    'SUB',
])

/** The fields of the records of a UCD file, without comments. */
function* fields(source: string): Iterable<string[]> {
    for (const line of source.split('\n')) {
        const values = (line.split('#', 1)[0] ?? '')
            .split(';')
            .map((field) => field.trim())
        if (values.length > 1) yield values
    }
}

/** The code points of a UCD range such as `0900..0903`. */
function* codes(range: string): Iterable<number> {
    const [start = '', end = start] = range.split('..')
    for (let code = scalar(start); code <= scalar(end); code++) yield code
}

function scalar(value: string): number {
    if (!/^[0-9A-F]{4,6}$/.test(value))
        throw new Error('Invalid UCD scalar ' + value)
    const result = Number.parseInt(value, 16)
    if (result > 0x10ffff) throw new Error('Out-of-range UCD scalar ' + value)
    return result
}

/** The values of `column` in `source`, by code point. */
function property(
    source: string,
    column = 1,
    rename: (value: string) => string = (value) => value,
    into = new Map<number, string>(),
): Map<number, string> {
    for (const values of fields(source)) {
        const value = values[column]
        if (value === undefined) throw new Error('Short UCD record')
        for (const code of codes(values[0] ?? '')) into.set(code, rename(value))
    }
    return into
}

/** The category of every code point, `O` where none applies. */
export function useCategories(sources: UseSources, width: number): Uint8Array {
    const syllabic = property(sources.syllabic)
    property(
        sources.syllabicOverrides,
        1,
        (value) =>
            // https://github.com/MicrosoftDocs/typography-issues/issues/336
            value === 'Consonant_Final_Modifier' ? 'Syllable_Modifier' : value,
        syllabic,
    )
    for (const code of genericBases) syllabic.set(code, 'Other')
    const positional = property(sources.positional)
    property(
        sources.positionalOverrides,
        1,
        (value) => (value === 'NA' ? 'Not_Applicable' : value),
        positional,
    )
    const joining = property(sources.arabicShaping, 2)
    // The file lists other properties of the same characters after it.
    const ignorable = new Set<number>()
    for (const [range = '', value] of fields(sources.coreProperties))
        if (value === 'Default_Ignorable_Code_Point')
            for (const code of codes(range)) ignorable.add(code)
    const general = property(sources.unicodeData, 2)
    const scripts = property(sources.scripts)

    // Only characters with Indic properties, a joining type, default
    // ignorables and spaces have a category of their own.
    const characters = new Set([
        ...syllabic.keys(),
        ...positional.keys(),
        ...joining.keys(),
        ...ignorable,
    ])
    for (const [code, value] of general)
        if (value === 'Zs') characters.add(code)

    const categories = new Uint8Array(width)
    for (const code of characters) {
        if (disabledScripts.has(scripts.get(code) ?? 'Unknown')) continue
        const character: Character = {
            code,
            syllabic: syllabicCategory(code, syllabic.get(code) ?? 'Other'),
            general: general.get(code) ?? 'Cn',
            ignorable: ignorable.has(code),
            joining: joining.get(code) ?? 'X',
        }
        const matches = rules.filter(([, rule]) => rule(character))
        const [match] = matches
        if (!match || matches.length > 1)
            throw new Error(
                `USE category of U+${hex(code)}: ${matches.map(([name]) => name).join(', ') || 'none'}`,
            )
        const name = positioned(
            match[0],
            code === 0x11302 || code === 0x11303 || code === 0x114c1
                ? 'Top'
                : (positional.get(code) ?? 'Not_Applicable'),
            code,
        )
        const number = numbers[name]
        if (number === undefined)
            throw new Error(`Unnumbered USE category ${name}`)
        categories[code] = number
    }
    return categories
}

/** The Indic syllabic category, with the corrections of gen-use-table.py. */
function syllabicCategory(code: number, value: string): string {
    if (code >= 0x1ce2 && code <= 0x1ce8) return 'Cantillation_Mark'
    if (
        (code >= 0x0f18 && code <= 0x0f19) ||
        (code >= 0x0f3e && code <= 0x0f3f)
    )
        return 'Vowel_Dependent'
    if (code === 0x1ced) return 'Tone_Mark'
    return value
}

/** The category with the position that its characters have. */
function positioned(category: string, position: string, code: number): string {
    const suffixes = positions[category]
    if (!suffixes) {
        if (
            !unpositioned.has(category) &&
            position !== 'Not_Applicable' &&
            position !== 'Visual_Order_Left' &&
            code !== 0x0f7f
        )
            throw new Error(`Unexpected position of U+${hex(code)}`)
        return category
    }
    const matches = Object.entries(suffixes).filter(([, values]) =>
        values.includes(position),
    )
    const [match] = matches
    if (!match || matches.length > 1)
        throw new Error(`Position of U+${hex(code)}: ${position}`)
    return category + match[0]
}

function hex(code: number) {
    return code.toString(16).toUpperCase().padStart(4, '0')
}
