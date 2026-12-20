import { describe, expect, test } from 'bun:test'
import type {
    XmlInvoiceAmount,
    XmlInvoiceQuantity,
    XmlInvoiceValue,
} from '../../../../invoice/Types/xml-invoice.ts'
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

/** A value of the XML; `text` is its character data, `value` the trimmed one. */
const value = (text: string, normalized = text.trim()): XmlInvoiceValue => ({
    value: normalized,
    text,
    line: 1,
    column: 1,
    path: '/x[1]',
})

const amount = (text: string, currency?: string): XmlInvoiceAmount => ({
    ...value(text),
    currency: currency === undefined ? undefined : value(currency),
})

const quantity = (text: string, unit?: string): XmlInvoiceQuantity => ({
    ...value(text),
    unitCode: unit === undefined ? undefined : value(unit),
})

describe('amounts', () => {
    test('take their own currency or the one of the invoice', () => {
        expect(amountText(amount('1234.5'), 'EUR')).toEqual({
            shown: '€1,234.50',
            original: '1234.5',
        })
        expect(amountText(amount('38.00', 'USD'), 'EUR')).toEqual({
            shown: '$38.00',
            original: '38.00 USD',
        })
        // Intl puts a no-break space after a currency code.
        expect(amountText(amount('-0.015', 'CHF'), 'EUR')?.shown).toBe(
            '-CHF\u00a00.015',
        )
    })

    test('keep values that are no amount as the XML has them', () => {
        expect(amountText(amount('1,5'), 'EUR')).toEqual({
            shown: '1,5',
            original: '1,5',
        })
        expect(amountText(amount('7.25', 'euro'), undefined)?.shown).toBe(
            '7.25 euro',
        )
        expect(amountText(amount('7.25'), undefined)?.shown).toBe('7.25')
        expect(amountText(amount('  '), 'EUR')).toBeUndefined()
        expect(amountText(undefined, 'EUR')).toBeUndefined()
    })
})

test('quantities and rates keep every digit', () => {
    expect(quantityText(quantity('12500.125', 'KGM'))).toEqual({
        shown: '12,500.125 kilogram (KGM)',
        original: '12500.125 KGM',
    })
    // A unit without a name in the table is shown as its code.
    expect(quantityText(quantity('3', 'XBX'))?.shown).toBe('3 XBX')
    expect(quantityText(quantity('3'))?.shown).toBe('3')
    expect(rateText(value('7.5'))).toEqual({ shown: '7.5%', original: '7.5' })
    expect(rateText(value('n/a'))?.shown).toBe('n/a')
})

test('dates of the calendar are formatted, others kept', () => {
    expect(dateText(value('20261218', '2026-12-18'))).toEqual({
        shown: 'Dec 18, 2026',
        original: '20261218',
    })
    expect(dateText(value('2026-02-30'))?.shown).toBe('2026-02-30')
    // CII format 610 is a month.
    expect(dateText(value('202612'))?.shown).toBe('202612')
    const period = (start?: string, end?: string) =>
        periodText({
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
    expect(countryText(value('AT'))?.shown).toBe('Austria (AT)')
    expect(countryText(value('de'))?.shown).toBe('de')
    expect(currencyText(value('EUR'))?.shown).toBe('Euro (EUR)')
    expect(currencyText(value('EURO'))?.shown).toBe('EURO')
})

test('identifiers name their scheme and IBANs come in groups', () => {
    expect(
        identifierText({ ...value('4000001000005'), scheme: value('0088') }),
    ).toEqual({
        shown: '4000001000005 (scheme 0088)',
        original: '4000001000005 0088',
    })
    expect(
        identifierText(
            { ...value('43222612'), scheme: value('STI') },
            value('1.0'),
        )?.shown,
    ).toBe('43222612 (scheme STI 1.0)')
    expect(identifierText({ ...value('A-1'), scheme: undefined })?.shown).toBe(
        'A-1',
    )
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
