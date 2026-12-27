// The units of measure that the invoice components, the PDF of invoice XML
// and the viewer name beside a quantity. The German names are among the
// German terms, so that a viewer in English does not load them.
import { cachedFormat } from './format.ts'
import type { CommonUnitCode } from './Types/unit-code.types.ts'
import type { UnitName } from './Types/unit-name.types.ts'

/** English names of the units that invoices commonly use. */
export const unitNames: Readonly<Record<CommonUnitCode, UnitName>> = {
    C62: { one: 'unit', other: 'units' },
    H87: { one: 'piece', other: 'pieces' },
    EA: 'each',
    XPP: { one: 'piece', other: 'pieces' },
    SET: { one: 'set', other: 'sets' },
    PR: { one: 'pair', other: 'pairs' },
    LS: { one: 'lump sum', other: 'lump sums' },
    SEC: { one: 'second', other: 'seconds' },
    MIN: { one: 'minute', other: 'minutes' },
    HUR: { one: 'hour', other: 'hours' },
    DAY: { one: 'day', other: 'days' },
    WEE: { one: 'week', other: 'weeks' },
    MON: { one: 'month', other: 'months' },
    ANN: { one: 'year', other: 'years' },
    GRM: { one: 'gram', other: 'grams' },
    KGM: { one: 'kilogram', other: 'kilograms' },
    TNE: { one: 'tonne', other: 'tonnes' },
    MMT: { one: 'millimetre', other: 'millimetres' },
    CMT: { one: 'centimetre', other: 'centimetres' },
    MTR: { one: 'metre', other: 'metres' },
    KMT: { one: 'kilometre', other: 'kilometres' },
    MTK: { one: 'square metre', other: 'square metres' },
    MTQ: { one: 'cubic metre', other: 'cubic metres' },
    MLT: { one: 'millilitre', other: 'millilitres' },
    LTR: { one: 'litre', other: 'litres' },
    KWH: { one: 'kilowatt hour', other: 'kilowatt hours' },
    P1: 'percent',
}

const pluralRules = new Map<string, Intl.PluralRules>()

/**
 * The name that `units` has for a code, in the plural form of `language` for
 * a decimal number, or undefined without one.
 */
export function unitName(
    language: string,
    units: Readonly<Record<string, UnitName>> | undefined,
    code: string,
    number: string,
): string | undefined {
    const name = units && Object.hasOwn(units, code) ? units[code] : undefined
    if (!name) return undefined
    if (typeof name === 'string') return name
    // Every digit is shown, and they count: "1 Stunde", "1,0 Stunden".
    const minimumFractionDigits = Math.min(
        number.split('.')[1]?.length ?? 0,
        20,
    )
    const rules = cachedFormat(
        pluralRules,
        `${language} ${minimumFractionDigits}`,
        () => new Intl.PluralRules(language, { minimumFractionDigits }),
    )
    return name[rules.select(Number(number))] ?? name.other
}
