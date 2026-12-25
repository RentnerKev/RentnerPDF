import { describe, expect, test } from 'bun:test'
import {
    accountAfter,
    accountPlaces,
    amountTokens,
    canonicalDate,
    canonicalNumber,
    dateTokens,
    identifierAfter,
    identifierPlaces,
    namePlaces,
    rateTokens,
} from '../../../../react/Components/InvoiceView/invoice-page-values.ts'
import { pageOf } from './invoice-pages.ts'

function readingsOf(
    tokens: readonly { readonly readings: readonly string[] }[],
) {
    return tokens.map(({ readings }) => readings)
}

/** The readings of each amount, then that of the amount it may end. */
function amountsOf(line: string) {
    return amountTokens(pageOf(0, [line])).map(({ readings, grouped }) =>
        readings.concat(grouped?.readings ?? []),
    )
}
function ratesOf(line: string) {
    return readingsOf(rateTokens(pageOf(0, [line])))
}
function datesOf(...lines: string[]) {
    return readingsOf(dateTokens([pageOf(0, lines)]).get(0)!)
}

describe('canonical values', () => {
    test('drops signs and zeros that do not change a number', () => {
        expect(canonicalNumber('0838.950')).toBe('838.95')
        expect(canonicalNumber('-5.00')).toBe('5')
        expect(canonicalNumber('19')).toBe('19')
        expect(canonicalNumber('1,5')).toBeUndefined()
    })

    test('takes only days of the calendar', () => {
        expect(canonicalDate('2026-12-01')).toBe('2026-12-01')
        expect(canonicalDate('2026-02-30')).toBeUndefined()
        expect(canonicalDate('20261201')).toBeUndefined()
    })
})

describe('amounts', () => {
    test('reads German and English amounts with two decimals', () => {
        expect(
            amountsOf('1.234,50 € · €1,234.50 · 1234,50 · 1\u202f234,50'),
        ).toEqual([['1234.5'], ['1234.5'], ['1234.5'], ['1234.5']])
        expect(amountsOf('-5,00 EUR')).toEqual([['5']])
    })

    test('reads thousands grouped with a space or an apostrophe as well', () => {
        expect(
            amountsOf("Zahlbetrag 1 234,56 EUR · CHF 1'234.56 · 1’234’567.80"),
        ).toEqual([
            ['234.56', '1234.56'],
            ['234.56', '1234.56'],
            ['567.8', '1234567.8'],
        ])
        // Cells that the text joins with a space.
        expect(amountsOf('MwSt 19 190,00')).toEqual([['190', '19190']])
        expect(amountsOf('2 345,00 690,00')).toEqual([['345', '2345'], ['690']])
    })

    test('reads no thousands where the groups do not fit', () => {
        // Groups that are not three digits long, or a leading zero.
        expect(amountsOf("12 34,56 · 1 23,45 · 12'34.56 · 0 123,45")).toEqual([
            ['34.56'],
            ['23.45'],
            ['34.56'],
            ['123.45'],
        ])
        // The decimals of an amount or a year are no group before it.
        expect(
            amountsOf('705,00 133,95 · 15.12.2026 838,95 · 1.12.26 838,95'),
        ).toEqual([['705'], ['133.95'], ['838.95'], ['838.95']])
    })

    test('reads amounts after numbers, dates, times and words', () => {
        expect(amountsOf('Zahlung 2026-12-01 838,95')).toEqual([['838.95']])
        expect(amountsOf('01/12/26 838,95')).toEqual([['838.95']])
        expect(amountsOf('14:30 838,95')).toEqual([['838.95']])
        expect(amountsOf('Art A12 45,00')).toEqual([['45']])
        expect(amountsOf('Menge 1 1.234,56')).toEqual([['1234.56']])
        expect(amountsOf('8 95,00')).toEqual([['95']])
    })

    test('leaves out numbers that are no amounts', () => {
        // Three decimals, one separator twice, a percentage, part of a date.
        expect(amountsOf('1.234 · 1.234.56 · 19,00 % · 01.12.2026')).toEqual([])
        expect(amountsOf('Art. 12345,678')).toEqual([])
    })
})

describe('rates', () => {
    test('reads percentages with and without a space', () => {
        expect(ratesOf('19 % · 7,5% · 0,00 %')).toEqual([
            ['19'],
            ['7.5'],
            ['0'],
        ])
    })

    test('does not take the end of a longer number', () => {
        expect(ratesOf('1019 %')).toEqual([])
    })
})

describe('dates', () => {
    test('reads German and English dates', () => {
        expect(
            datesOf(
                '01.12.2026 · 1.12.26 · 1. 12. 2026 · 2026-12-01',
                '1. Dezember 2026 · 1 December 2026 · 01 Dec. 2026',
                'Dec 1, 2026 · December 1st, 2026 · 1. Dez. 2026',
            ),
        ).toEqual(Array.from({ length: 10 }, () => ['2026-12-01']))
    })

    test('reads no day the calendar does not have', () => {
        expect(datesOf('31.02.2026 · 2026-13-01')).toEqual([])
    })

    test('keeps a slash date open until another one decides the order', () => {
        expect(datesOf('01/12/2026')).toEqual([['2026-12-01', '2026-01-12']])
        expect(datesOf('01/12/2026', '25/12/2026')).toEqual([
            ['2026-12-01'],
            ['2026-12-25'],
        ])
        expect(datesOf('12/01/2026', '12/15/2026')).toEqual([
            ['2026-12-01'],
            ['2026-12-15'],
        ])
    })

    test('does not let a date whose day is its month decide the order', () => {
        expect(datesOf('12/12/2026', '01/11/2027')).toEqual([
            ['2026-12-12'],
            ['2027-11-01', '2027-01-11'],
        ])
        expect(datesOf('12/12/2026', '01/11/2027', '12/25/2026')).toEqual([
            ['2026-12-12'],
            ['2027-01-11'],
            ['2026-12-25'],
        ])
    })

    test('lets a slash date on another page decide the order', () => {
        const dates = dateTokens([
            pageOf(0, ['01/12/2026']),
            pageOf(1, ['25/12/2026']),
        ])
        expect(readingsOf(dates.get(0)!)).toEqual([['2026-12-01']])
    })
})

describe('identifiers and names', () => {
    const page = pageOf(0, [
        'RE-42 · 42 · 1424 · 42-A',
        'Muster GmbH & Co. KG',
        'Neue Muster GmbH',
        ['Kunde', 'Muster GmbH'],
        'Muster',
        'GmbH, Musterstadt',
    ])

    test('finds an identifier only on its own', () => {
        const places = identifierPlaces(page, '42')
        expect(places.map((range) => page.text.slice(...range))).toEqual(['42'])
        expect(places[0]![0]).toBe(page.text.indexOf(' 42 ') + 1)
    })

    test('finds a name only at the start or end of its cell', () => {
        const places = namePlaces(page, 'muster gmbh')
        expect(places.map((range) => page.text.slice(...range))).toEqual([
            'muster gmbh',
            'muster\ngmbh',
        ])
    })

    test('finds an account written in groups', () => {
        const accounts = pageOf(0, [
            'IBAN DE02 1203 0000 0000 2020 51',
            'DE 123 456 789 · DE123456789 0',
        ])
        expect(
            accountPlaces(accounts, 'de02120300000000202051').map((range) =>
                accounts.text.slice(...range),
            ),
        ).toEqual(['de02 1203 0000 0000 2020 51'])
        expect(
            accountPlaces(accounts, 'de123456789').map((range) =>
                accounts.text.slice(...range),
            ),
        ).toEqual(['de 123 456 789'])
    })

    test('reads the value right after a label on its line', () => {
        const labelled = pageOf(0, [
            'Rechnungsnr.: RE-2026-1, vom',
            'IBAN: DE02 1203 0000 0000 2020 51 BIC: BYLADEM1001',
            'USt-IdNr.:',
            'DE123456789',
        ])
        function after(label: string) {
            return labelled.text.indexOf(label) + label.length
        }
        function text(range: readonly [number, number] | undefined) {
            return range && labelled.text.slice(...range)
        }
        expect(text(identifierAfter(labelled, after('rechnungsnr.')))).toBe(
            're-2026-1',
        )
        expect(text(accountAfter(labelled, after('iban'), 'iban'))).toBe(
            'de02 1203 0000 0000 2020 51',
        )
        // The value of a label stands on its line.
        expect(
            accountAfter(labelled, after('ust-idnr.'), 'vatId'),
        ).toBeUndefined()
    })
})
