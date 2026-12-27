// `numberFormat()` writes amounts as `Intl` does, `formatAmount()` as the
// table cells of the engine do.
import { afterAll, beforeAll, describe, expect, test } from 'bun:test'
import {
    Cell,
    createEngine,
    Document,
    type Engine,
    formatAmount,
    type NumberFormat,
    numberFormat,
    Page,
    Row,
    Table,
    Text,
} from '../../index.ts'
import * as react from '../../react.ts'
import { same } from '../same-bytes.ts'

const amounts = [
    0,
    1,
    -1,
    99,
    -100,
    123_456,
    -123_456,
    1_234_567_890,
    Number.MAX_SAFE_INTEGER,
    Number.MIN_SAFE_INTEGER,
]

const locales = [
    ['de-DE', 'EUR'],
    ['de-AT', 'EUR'],
    ['de-CH', 'CHF'],
    ['en-US', 'USD'],
    ['en-GB', 'GBP'],
    ['fr-FR', 'EUR'],
    ['es-ES', 'EUR'],
    ['pl-PL', 'PLN'],
    ['nl-NL', 'EUR'],
    ['sv-SE', 'SEK'],
    ['ja-JP', 'JPY'],
    ['en-US', 'KWD'],
] as const

describe('numberFormat', () => {
    test('takes the separators and the currency from the locale', () => {
        expect(numberFormat('de-DE', 'EUR')).toEqual({
            minorUnits: 2,
            decimal: ',',
            group: '.',
            prefix: '',
            suffix: '\u{a0}€',
        })
        expect(numberFormat('en-US', 'USD')).toEqual({
            minorUnits: 2,
            decimal: '.',
            group: ',',
            prefix: '$',
            suffix: '',
        })
    })

    test.each(locales)('writes %s %s as Intl does', (locale, currency) => {
        const format = numberFormat(locale, currency)
        const intl = new Intl.NumberFormat(locale, {
            style: 'currency',
            currency,
            useGrouping: true,
        })
        const scale = 10 ** (format.minorUnits ?? 0)
        for (const amount of [0, 5, 99, 123_456, 987_654_321]) {
            expect(formatAmount(amount, format)).toBe(
                intl.format(amount / scale),
            )
        }
    })

    test('counts in the minor unit of ISO 4217 on every runtime', () => {
        const digits = Object.fromEntries(
            ['JPY', 'KRW', 'EUR', 'HUF', 'IDR', 'KWD', 'IQD', 'CLF'].map(
                (currency) => [
                    currency,
                    numberFormat('en', currency).minorUnits,
                ],
            ),
        )
        expect(digits).toEqual({
            JPY: 0,
            KRW: 0,
            EUR: 2,
            HUF: 2,
            IDR: 2,
            KWD: 3,
            IQD: 3,
            CLF: 4,
        })
        expect(numberFormat('de-DE', 'jpy')).toEqual(
            numberFormat('de-DE', 'JPY'),
        )
    })

    test('starts negative amounts with the minus sign', () => {
        expect(formatAmount(-123_456, numberFormat('nl-NL', 'EUR'))).toBe(
            '-€\u{a0}1.234,56',
        )
    })

    test.each([
        ['en-IN', 'INR', '₹1,23,45,67,890.12'],
        ['ar-EG', 'EGP', 'digits 0 to 9'],
    ])('fails for %s, which it cannot express', (locale, currency, message) => {
        expect(() => numberFormat(locale, currency)).toThrow(RangeError)
        expect(() => numberFormat(locale, currency)).toThrow(message)
    })

    test('fails for an unknown locale or currency', () => {
        // Intl alone would take the locale of the machine.
        expect(() => numberFormat('xx', 'EUR')).toThrow(
            'does not know the number formats of the locale "xx"',
        )
        expect(() => numberFormat('de_DE', 'EUR')).toThrow(RangeError)
        expect(() => numberFormat('de-DE', 'Euro')).toThrow(RangeError)
    })
})

/** The amounts as the cells of a table write them, or as their text. */
function amountCells(format: NumberFormat, asText: boolean) {
    return (
        <Document>
            <Page size="A3">
                <Table columns={[{ width: '60mm', format }]}>
                    {amounts.map((amount) => (
                        <Row>
                            {asText ? (
                                <Cell>{formatAmount(amount, format)}</Cell>
                            ) : (
                                <Cell value={amount} />
                            )}
                        </Row>
                    ))}
                </Table>
            </Page>
        </Document>
    )
}

describe('formatAmount', () => {
    const engines: { engine?: Engine } = {}
    beforeAll(async () => {
        engines.engine = await createEngine()
    })
    afterAll(async () => {
        await engines.engine?.close()
    })

    test.each<[string, NumberFormat]>([
        ...locales.map(([locale, currency]): [string, NumberFormat] => [
            `${locale} ${currency}`,
            numberFormat(locale, currency),
        ]),
        ['nothing', {}],
        ['only minor units', { minorUnits: 2 }],
        [
            'special replacement patterns',
            { minorUnits: 3, group: '$&', prefix: '$1 ', suffix: " $'" },
        ],
    ])('writes the text of the cells: %s', async (_name, format) => {
        const engine = engines.engine!
        const [cells, texts] = await Promise.all([
            engine.render(amountCells(format, false)),
            engine.render(amountCells(format, true)),
        ])
        expect(same(cells, texts)).toBe(true)
    })

    test('the spaces of the locales need no other font', async () => {
        const { warnings } = await engines.engine!.renderDetailed(
            <Document>
                <Page>
                    {locales
                        .filter(([locale]) => locale !== 'ja-JP')
                        .map(([locale, currency]) => (
                            <Text>
                                {formatAmount(
                                    -123_456_789,
                                    numberFormat(locale, currency),
                                )}
                            </Text>
                        ))}
                </Page>
            </Document>,
        )
        expect(warnings).toEqual([])
    })

    test('refuses amounts that are no integers', () => {
        const format = numberFormat('de-DE', 'EUR')
        for (const amount of [12.5, Number.NaN, Infinity, 2 ** 53]) {
            expect(() => formatAmount(amount, format)).toThrow(
                'is not a safe integer; use minor units, such as cents',
            )
        }
    })

    test('refuses decimal places that a table refuses', () => {
        for (const minorUnits of [2.5, -1, 19, Number.NaN]) {
            expect(() => formatAmount(1, { minorUnits })).toThrow(
                `minorUnits must be an integer from 0 to 18; got ${minorUnits}`,
            )
        }
        expect(formatAmount(-1, { minorUnits: 18 })).toBe(
            '-0.000000000000000001',
        )
    })

    test('comes with the React entry too', () => {
        expect(react.formatAmount).toBe(formatAmount)
        expect(react.numberFormat).toBe(numberFormat)
    })
})
