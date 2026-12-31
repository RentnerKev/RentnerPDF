// The codes of an invoice: what a wrong one should have been.
import { closestName } from '../engine/closest-name.ts'
import { displayName } from './format.ts'
import { germanInvoiceTerms } from './german-terms.ts'
import { expected } from './issues.ts'
import type { InvoiceType } from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { CommonUnitCode, InvoiceUnit } from './Types/unit-code.types.ts'
import type { UnitName } from './Types/unit-name.types.ts'
import { unitCodeGroups } from './unit-codes.generated.ts'
import { unitNames } from './unit-names.ts'

/** The code of UNTDID 1001 for each type of invoice. */
export const invoiceTypeCodes = {
    invoice: '380',
    'credit-note': '381',
    'corrected-invoice': '384',
} as const satisfies Readonly<Record<InvoiceType, string>>

/** The code of every unit that has a name. */
const unitCodes: Readonly<Record<InvoiceUnit, CommonUnitCode>> = {
    unit: 'C62',
    piece: 'H87',
    set: 'SET',
    pair: 'PR',
    'lump-sum': 'LS',
    second: 'SEC',
    minute: 'MIN',
    hour: 'HUR',
    day: 'DAY',
    week: 'WEE',
    month: 'MON',
    year: 'ANN',
    g: 'GRM',
    kg: 'KGM',
    t: 'TNE',
    mm: 'MMT',
    cm: 'CMT',
    m: 'MTR',
    km: 'KMT',
    m2: 'MTK',
    m3: 'MTQ',
    ml: 'MLT',
    l: 'LTR',
    kWh: 'KWH',
    percent: 'P1',
}

/** Usual abbreviations of units in English and German, besides their names. */
const unitAbbreviations: Readonly<Partial<Record<CommonUnitCode, string>>> = {
    H87: 'pc pcs pce stk st stck stueck',
    LS: 'flat pauschal psch',
    SEC: 's sek',
    HUR: 'h hr hrs std stdn',
    DAY: 'd',
    WEE: 'wk wo',
    MON: 'mo mth',
    ANN: 'yr',
    GRM: 'g',
    KGM: 'kg kilo kilos',
    TNE: 't to',
    MMT: 'mm millimeters',
    CMT: 'cm centimeter centimeters',
    MTR: 'm meters lfm',
    KMT: 'km kilometers',
    MTK: 'm2 qm sqm squaremeter squaremeters',
    MTQ: 'm3 cbm cubicmeter cubicmeters',
    MLT: 'ml milliliters',
    LTR: 'l ltr liters',
    P1: '%',
}

/** Text without its case, dots and spaces: `Std.` and `std` are the same. */
function comparable(text: string): string {
    return text
        .normalize('NFKC')
        .toLowerCase()
        .replace(/[^\p{L}\p{N}%€$£]/gu, '')
}

/** The unit codes found so far: every line of an invoice looks one up. */
const foundUnitCodes = new Set<string>()

/** Whether UN/ECE Recommendation 20 or 21 has the code. */
function isUnitCode(code: string): boolean {
    if (foundUnitCodes.has(code)) return true
    if (!/^[A-Z\d]{1,3}$/u.test(code)) return false
    const [start, third] = [code.slice(0, 2), code[2]]
    const end = third === undefined ? '(?: |$)' : `[^ ]*${third}`
    const isFound = new RegExp(`(?:^| )${start}${end}`, 'u').test(
        unitCodeGroups,
    )
    if (isFound) foundUnitCodes.add(code)
    return isFound
}

function namesOf(name: UnitName): readonly string[] {
    return typeof name === 'string' ? [name] : Object.values(name)
}

/** The unit code that a name, an abbreviation or another case stands for. */
function unitCodeFor(text: string): string | undefined {
    const wanted = comparable(text)
    const german: Readonly<Record<string, UnitName>> = germanInvoiceTerms.units
    for (const [code, name] of Object.entries(unitNames)) {
        const abbreviations = unitAbbreviations[code as CommonUnitCode]
        const names = [
            ...namesOf(name),
            ...namesOf(german[code] ?? name),
            ...(abbreviations?.split(' ') ?? []),
        ]
        if (names.some((candidate) => comparable(candidate) === wanted))
            return code
    }
    const capital = text.trim().toUpperCase()
    return isUnitCode(capital) ? capital : undefined
}

// These lists stay strings until a code is wrong, so that bundlers can drop
// them where nobody needs them.
const alphabet = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ'

/** Codes that `Intl` may name and the country list of EN 16931 lacks. */
const otherRegions =
    'AC AN BU CP CQ CS DD DG DY EA EU EZ FX HV IC NH NT QO RH SU TA TP UK UN VD XA XB XK YD YU ZR ZZ'

/** The currencies to suggest: those of Europe and other common ones. */
const commonCurrencies =
    'EUR CHF GBP USD AED ALL AUD BAM BRL CAD CNY CZK DKK HKD HUF ILS INR ISK JPY KRW MDL MKD MXN NOK NZD PLN RON RSD SEK SGD THB TRY UAH ZAR'

const currencySymbols = new Map([
    ['€', 'EUR'],
    ['$', 'USD'],
    ['£', 'GBP'],
])

/** The code of the country or currency with this name, or in another case. */
function namedCodeFor(
    type: 'region' | 'currency',
    text: string,
): string | undefined {
    const wanted = comparable(text)
    const letters = Array.from(alphabet)
    const codes =
        type === 'currency'
            ? commonCurrencies.split(' ')
            : letters
                  .flatMap((first) => letters.map((second) => first + second))
                  .filter(
                      (code) =>
                          !otherRegions.includes(code) &&
                          displayName('en', type, code) !== undefined,
                  )
    return codes.find(
        (code) =>
            code.toLowerCase() === wanted ||
            ['en', 'de'].some(
                (locale) =>
                    comparable(displayName(locale, type, code) ?? '') ===
                    wanted,
            ),
    )
}

/** The question whether a wrong code was meant to be another one. */
function suggestion(
    value: unknown,
    codeFor: (text: string) => string | undefined,
): string {
    if (typeof value !== 'string' || comparable(value) === '') return ''
    const code = codeFor(value)
    return code === undefined ? '' : `Did you mean "${code}"?`
}

/** What to write instead of a wrong unit. */
function unitHint(unit: unknown): string {
    const names = Object.keys(unitCodes)
    if (typeof unit === 'string' && comparable(unit) !== '') {
        const code = unitCodeFor(unit)
        const name =
            code === undefined
                ? closestName(unit.trim(), names)
                : names.find(
                      (known) => unitCodes[known as InvoiceUnit] === code,
                  )
        if (name !== undefined) return `Did you mean "${name}"?`
        if (code !== undefined) return `Did you mean unitCode: "${code}"?`
    }
    return `The names are ${names.join(', ')}. Other units have a unitCode`
}

/** The code of the unit of a line, from its name or its code. */
export function inputUnit(
    unit: unknown,
    unitCode: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (unit === undefined) {
        return unitCode === undefined
            ? unitCodes.unit
            : inputUnitCode(unitCode, `${path}.unitCode`, report)
    }
    if (typeof unit !== 'string' || !Object.hasOwn(unitCodes, unit)) {
        report(
            `${path}.unit`,
            expected(
                'the name of a unit, such as "hour"',
                unit,
                unitHint(unit),
            ),
        )
        return ''
    }
    const code = unitCodes[unit as InvoiceUnit]
    if (unitCode !== undefined && unitCode !== code) {
        report(
            `${path}.unit`,
            `The unit "${unit}" has the code "${code}", which is not the unitCode of the line. Set only one of them`,
        )
    }
    return code
}

function inputUnitCode(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value === 'string' && isUnitCode(value)) return value
    const hint = suggestion(value, unitCodeFor)
    report(
        path,
        expected(
            'a unit code of UN/ECE Recommendation 20 or 21',
            value,
            `${hint && `${hint} `}Common codes are "C62" (one), "H87" (piece), "HUR" (hour), "DAY" (day), "MON" (month), "KGM" (kilogram), "MTR" (metre) and "LS" (lump sum). All codes: https://docs.peppol.eu/poacc/billing/3.0/codelist/UNECERec20/`,
        ),
    )
    return ''
}

/** The scheme of an item number: a code of the list ISO 6523 ICD. */
export function inputItemScheme(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value === 'string' && /^\d{4}$/u.test(value)) return value
    report(
        path,
        expected(
            'an identifier scheme of ISO 6523 with four digits, such as "0160" for a GTIN',
            value,
        ),
    )
    return ''
}

export function inputCurrency(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value === 'string' && /^[A-Z]{3}$/u.test(value)) return value
    const hint = suggestion(
        value,
        (text) =>
            currencySymbols.get(comparable(text)) ??
            namedCodeFor('currency', text),
    )
    report(
        path,
        expected('an ISO 4217 currency code, such as "EUR"', value, hint),
    )
    return ''
}

export function inputCountry(
    value: unknown,
    path: string,
    report: ReportMistake,
): string {
    if (typeof value === 'string' && /^[A-Z]{2}$/u.test(value)) return value
    const hint = suggestion(value, (text) => namedCodeFor('region', text))
    report(
        path,
        expected(
            'an ISO 3166-1 alpha-2 country code, such as "DE"',
            value,
            hint,
        ),
    )
    return ''
}
