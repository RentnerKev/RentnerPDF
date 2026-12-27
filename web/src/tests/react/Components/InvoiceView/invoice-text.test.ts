import { describe, expect, test } from 'bun:test'
import type {
    XmlInvoiceAmount,
    XmlInvoiceQuantity,
    XmlInvoiceValue,
} from '../../../../invoice/Types/xml-invoice.types.ts'
import { documentTypes } from '../../../../react/Components/InvoiceView/invoice-codes.ts'
import {
    accountText,
    amountText,
    codeText,
    countryText,
    currencyText,
    dateText,
    identifierText,
    periodText,
    plainText,
    quantityText,
    rateText,
} from '../../../../react/Components/InvoiceView/invoice-text.ts'
import type { InvoiceText } from '../../../../react/Components/InvoiceView/Types/invoice-view.types.ts'
import { viewerGerman } from '../../../../react/Components/PdfViewer/viewer-german.ts'
import { viewerText } from '../../../../react/Components/PdfViewer/viewer-text.ts'

const english = viewerText()
const german = viewerText(viewerGerman)

/** A value of the XML; `text` is its character data, `value` the trimmed one. */
function value(text: string, normalized = text.trim()): XmlInvoiceValue {
    return {
        value: normalized,
        text,
        line: 1,
        column: 1,
        path: '/x[1]',
    }
}

function amount(text: string, currency?: string): XmlInvoiceAmount {
    return {
        ...value(text),
        currency: currency === undefined ? undefined : value(currency),
    }
}

function quantity(text: string, unit?: string): XmlInvoiceQuantity {
    return {
        ...value(text),
        unitCode: unit === undefined ? undefined : value(unit),
    }
}

describe('amounts', () => {
    test('take their own currency or the one of the invoice', () => {
        expect(amountText(english, amount('1234.5'), 'EUR')).toEqual({
            shown: '€1,234.50',
            original: '1234.5',
        })
        expect(amountText(english, amount('38.00', 'USD'), 'EUR')).toEqual({
            shown: '$38.00',
            original: '38.00 USD',
        })
        // Intl puts a no-break space after a currency code.
        expect(amountText(english, amount('-0.015', 'CHF'), 'EUR')?.shown).toBe(
            '-CHF\u00a00.015',
        )
    })

    test('keep values that are no amount as the XML has them', () => {
        expect(amountText(english, amount('1,5'), 'EUR')).toEqual({
            shown: '1,5',
            original: '1,5',
        })
        expect(
            amountText(english, amount('7.25', 'euro'), undefined)?.shown,
        ).toBe('7.25 euro')
        expect(amountText(english, amount('7.25'), undefined)?.shown).toBe(
            '7.25',
        )
        expect(amountText(english, amount('  '), 'EUR')).toBeUndefined()
        expect(amountText(english, undefined, 'EUR')).toBeUndefined()
    })
})

test('quantities and rates keep every digit', () => {
    expect(quantityText(english, quantity('12500.125', 'KGM'))).toEqual({
        shown: '12,500.125 kilograms (KGM)',
        original: '12500.125 KGM',
    })
    // A unit without a name in the table is shown as its code.
    expect(quantityText(english, quantity('3', 'XBX'))?.shown).toBe('3 XBX')
    expect(quantityText(english, quantity('3'))?.shown).toBe('3')
    expect(rateText(english, value('7.5'))).toEqual({
        shown: '7.5%',
        original: '7.5',
    })
    expect(rateText(english, value('n/a'))?.shown).toBe('n/a')
})

test('dates of the calendar are formatted, others kept', () => {
    expect(dateText(english, value('20261218', '2026-12-18'))).toEqual({
        shown: 'Dec 18, 2026',
        original: '20261218',
    })
    expect(dateText(english, value('2026-02-30'))?.shown).toBe('2026-02-30')
    // CII format 610 is a month.
    expect(dateText(english, value('202612'))?.shown).toBe('202612')
    function period(start?: string, end?: string) {
        return periodText(english, {
            line: 1,
            column: 1,
            path: '/p[1]',
            start:
                start === undefined
                    ? undefined
                    : { ...value(start), format: undefined },
            end:
                end === undefined
                    ? undefined
                    : { ...value(end), format: undefined },
        })
    }
    expect(period('2026-11-01', '2026-11-30')).toEqual({
        shown: 'Nov 1, 2026 – Nov 30, 2026',
        original: '2026-11-01 – 2026-11-30',
    })
    expect(period('2026-11-01')?.shown).toBe('from Nov 1, 2026')
    expect(period(undefined, '2026-11-30')?.shown).toBe('until Nov 30, 2026')
    expect(period()).toBeUndefined()
})

test('codes have their names beside them where the view knows one', () => {
    expect(codeText(value('381'), documentTypes)).toEqual({
        shown: 'Credit note (381)',
        original: '381',
    })
    expect(codeText(value('999'), documentTypes)?.shown).toBe('999')
    // Only the table's own entries are names.
    expect(codeText(value('constructor'), documentTypes)?.shown).toBe(
        'constructor',
    )
    expect(countryText(english, value('AT'))?.shown).toBe('Austria (AT)')
    expect(countryText(english, value('de'))?.shown).toBe('de')
    expect(currencyText(english, value('EUR'))?.shown).toBe('Euro (EUR)')
    expect(currencyText(english, value('EURO'))?.shown).toBe('EURO')
})

test('identifiers name their scheme and IBANs come in groups', () => {
    expect(
        identifierText(english, {
            ...value('4000001000005'),
            scheme: value('0088'),
        }),
    ).toEqual({
        shown: '4000001000005 (scheme 0088)',
        original: '4000001000005 0088',
    })
    expect(
        identifierText(
            english,
            { ...value('43222612'), scheme: value('STI') },
            value('1.0'),
        )?.shown,
    ).toBe('43222612 (scheme STI 1.0)')
    expect(
        identifierText(english, { ...value('A-1'), scheme: undefined })?.shown,
    ).toBe('A-1')
    expect(accountText(value('DE02120300000000202051'))).toEqual({
        shown: 'DE02 1203 0000 0000 2020 51',
        original: 'DE02120300000000202051',
    })
    expect(accountText(value('1234567'))?.shown).toBe('1234567')
})

test('values keep their original text without surrounding space', () => {
    expect(plainText(value('\n  Example  \n'))).toEqual({
        shown: 'Example',
        original: 'Example',
    })
    expect(plainText(value(''))).toBeUndefined()
})

function shown(text: InvoiceText | undefined) {
    return text?.shown
}

function units(text: string, unit: string) {
    return shown(quantityText(german, quantity(text, unit)))
}

describe('German formats', () => {
    test('write amounts, rates and quantities with a comma', () => {
        expect(amountText(german, amount('1234.5'), 'EUR')).toEqual({
            shown: '1.234,50\u00a0€',
            // The XML stays as it is.
            original: '1234.5',
        })
        expect(shown(amountText(german, amount('-0.015', 'CHF'), 'EUR'))).toBe(
            '-0,015\u00a0CHF',
        )
        expect(shown(amountText(german, amount('7.25'), undefined))).toBe(
            '7,25',
        )
        expect(shown(amountText(german, amount('1,5'), 'EUR'))).toBe('1,5')
        expect(shown(rateText(german, value('19')))).toBe('19\u00a0%')
        expect(shown(rateText(german, value('5.5')))).toBe('5,5\u00a0%')
        expect(shown(quantityText(german, quantity('1234.5', 'KGM')))).toBe(
            '1.234,5 Kilogramm (KGM)',
        )
    })

    test('name units for one and for many', () => {
        expect(units('1', 'HUR')).toBe('1 Stunde (HUR)')
        // A correction takes back one hour.
        expect(units('-1', 'HUR')).toBe('-1 Stunde (HUR)')
        expect(units('-2', 'HUR')).toBe('-2 Stunden (HUR)')
        expect(units('0', 'HUR')).toBe('0 Stunden (HUR)')
        // With decimals it is always the plural in German.
        expect(units('1.0', 'HUR')).toBe('1,0 Stunden (HUR)')
        expect(units('1.5', 'HUR')).toBe('1,5 Stunden (HUR)')
        expect(units('-1.00', 'HUR')).toBe('-1,00 Stunden (HUR)')
        expect(units(`1.${'0'.repeat(200)}`, 'HUR')).toEndWith(
            '0 Stunden (HUR)',
        )
        expect(units('2', 'H87')).toBe('2 Stück (H87)')
        expect(units('2', 'XYZ')).toBe('2 XYZ')
        // Text that is no number stays as it is.
        expect(units('1,5', 'HUR')).toBe('1,5 Stunden (HUR)')
    })

    test('a replaced unit has its name beside every number', () => {
        const own = viewerText({
            ...viewerGerman,
            units: { ...viewerGerman.units, HUR: 'Std.' },
        })
        function hours(text: string) {
            return shown(quantityText(own, quantity(text, 'HUR')))
        }
        expect(['1', '-1', '1.5', '8'].map(hours)).toEqual([
            '1 Std. (HUR)',
            '-1 Std. (HUR)',
            '1,5 Std. (HUR)',
            '8 Std. (HUR)',
        ])
        expect(shown(quantityText(own, quantity('2', 'DAY')))).toBe(
            '2 Tage (DAY)',
        )
    })

    test('units follow the plural forms of any language', () => {
        const polish = viewerText({
            locale: 'pl',
            units: {
                HUR: {
                    one: 'godzina',
                    few: 'godziny',
                    many: 'godzin',
                    other: 'godziny',
                },
                // Forms that are missing take the last one.
                DAY: { one: 'dzień', other: 'dni' },
            },
        })
        function names(unit: string) {
            return ['1', '3', '5', '1.5'].map((text) =>
                shown(quantityText(polish, quantity(text, unit))),
            )
        }
        expect(names('HUR')).toEqual([
            '1 godzina (HUR)',
            '3 godziny (HUR)',
            '5 godzin (HUR)',
            '1,5 godziny (HUR)',
        ])
        expect(names('DAY')).toEqual([
            '1 dzień (DAY)',
            '3 dni (DAY)',
            '5 dni (DAY)',
            '1,5 dni (DAY)',
        ])
    })

    test('English names units for one and for many as well', () => {
        expect(
            ['1', '-1', '1.0', '8'].map((text) =>
                shown(quantityText(english, quantity(text, 'HUR'))),
            ),
        ).toEqual([
            '1 hour (HUR)',
            '-1 hour (HUR)',
            '1.0 hours (HUR)',
            '8 hours (HUR)',
        ])
    })

    test('an English name keeps its plural forms in another language', () => {
        // Japanese has one form for every number, French has the singular
        // for 1.5.
        for (const [locale, one, oneAndAHalf] of [
            ['ja', '1 day (DAY)', '1.5 days (DAY)'],
            ['fr', '1 day (DAY)', '1,5 days (DAY)'],
        ] as const) {
            const text = viewerText({ locale, units: { HUR: 'h', DAY: '' } })
            expect(shown(quantityText(text, quantity('1', 'DAY')))).toBe(one)
            expect(shown(quantityText(text, quantity('1.5', 'DAY')))).toBe(
                oneAndAHalf,
            )
        }
    })

    test('write dates as in Germany', () => {
        expect(dateText(german, value('20261224', '2026-12-24'))).toEqual({
            shown: '24.12.2026',
            original: '20261224',
        })
        function date(text: string) {
            return { ...value(text), format: undefined }
        }
        function period(start?: string, end?: string) {
            return shown(
                periodText(german, {
                    line: 1,
                    column: 1,
                    path: '/p[1]',
                    start: start === undefined ? undefined : date(start),
                    end: end === undefined ? undefined : date(end),
                }),
            )
        }
        expect(period('2026-11-01', '2026-11-30')).toBe(
            '01.11.2026 – 30.11.2026',
        )
        expect(period('2026-11-01')).toBe('ab 01.11.2026')
        expect(period(undefined, '2026-11-30')).toBe('bis 30.11.2026')
    })

    test('name countries, currencies and schemes', () => {
        expect(shown(countryText(german, value('AT')))).toBe('Österreich (AT)')
        expect(shown(currencyText(german, value('USD')))).toBe(
            'US-Dollar (USD)',
        )
        expect(
            shown(
                identifierText(german, {
                    ...value('4000001000005'),
                    scheme: value('0088'),
                }),
            ),
        ).toBe('4000001000005 (Schema 0088)')
    })

    test('follow the locale of a language', () => {
        const swiss = viewerText({ ...viewerGerman, locale: 'de-CH' })
        expect(shown(amountText(swiss, amount('1234.5'), 'CHF'))).toBe(
            new Intl.NumberFormat('de-CH', {
                style: 'currency',
                currency: 'CHF',
            }).format(1234.5),
        )
        // A language without its own texts still has its formats.
        const french = viewerText({ locale: 'fr' })
        expect(shown(rateText(french, value('5.5')))).toMatch(/^5,5\s%$/)
        expect(shown(countryText(french, value('DE')))).toBe('Allemagne (DE)')
    })
})
