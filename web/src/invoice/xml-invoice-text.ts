// Values of an invoice XML as the PDF view shows them, in the document
// language. The XML is not validated: a value that does not fit its format,
// such as an amount that is no decimal number, is shown as the XML has it.
import {
    displayName,
    formatAccount,
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from './format.ts'
import type { InvoiceLabels } from './labels.ts'
import type {
    XmlInvoiceAllowanceCharge,
    XmlInvoiceAmount,
    XmlInvoiceIdentifier,
    XmlInvoicePeriod,
    XmlInvoicePrice,
    XmlInvoiceQuantity,
    XmlInvoiceTax,
    XmlInvoiceValue,
} from './Types/xml-invoice.types.ts'
import type { XmlInvoiceText } from './Types/xml-invoice-view.types.ts'
import { unitName } from './unit-names.ts'

const decimalPattern = /^[+-]?\d+(?:\.\d+)?$/
const datePattern = /^\d{4}-\d{2}-\d{2}$/
const currencyPattern = /^[A-Z]{3}$/

/** The values that exist. */
export function present(
    values: readonly (string | undefined)[],
): readonly string[] {
    return values.filter((value) => value !== undefined)
}

/** The values that exist, joined, or undefined without any. */
export function joined(
    separator: string,
    ...parts: readonly (string | undefined)[]
): string | undefined {
    const values = present(parts)
    return values.length === 0 ? undefined : values.join(separator)
}

/** The name of a code in a table, its own entries only. */
export function codeName(
    names: Readonly<Record<string, string>>,
    code: string,
): string | undefined {
    return Object.hasOwn(names, code) ? names[code] : undefined
}

/** A code with its name beside it, or alone without one. */
function named(code: string, name: string | undefined): string {
    return name === undefined ? code : `${name} (${code})`
}

/** A value as it is, or undefined for an absent or empty one. */
function plain(value: XmlInvoiceValue | undefined): string | undefined {
    return value?.value === undefined || value.value === ''
        ? undefined
        : value.value
}

function isCalendarDate(value: string): boolean {
    return (
        datePattern.test(value) &&
        !Number.isNaN(Date.parse(value)) &&
        new Date(value).toISOString().startsWith(value)
    )
}

/**
 * The formats of the values of one invoice: numbers, dates and amounts in
 * the document language, amounts in their own currency or else in the
 * invoice currency.
 */
export function xmlInvoiceText(
    locale: string,
    labels: InvoiceLabels,
    invoiceCurrency: string | undefined,
): XmlInvoiceText {
    // The decimal format does not use the currency.
    const { decimal: decimalOf } = invoiceNumberFormats(locale, 'XXX')
    const percentOf = invoiceRateFormat(locale, decimalOf)

    function decimal(value: XmlInvoiceValue | undefined) {
        const text = plain(value)
        return text !== undefined && decimalPattern.test(text)
            ? decimalOf(text)
            : text
    }

    function rate(value: XmlInvoiceValue | undefined) {
        const text = plain(value)
        return text !== undefined && decimalPattern.test(text)
            ? percentOf(text)
            : text
    }

    function money(amount: XmlInvoiceAmount | undefined) {
        const text = plain(amount)
        if (text === undefined) return undefined
        const currency = plain(amount?.currency) ?? invoiceCurrency
        if (!decimalPattern.test(text))
            return joined(' ', text, plain(amount?.currency))
        if (currency === undefined) return decimalOf(text)
        if (currencyPattern.test(currency)) {
            return invoiceNumberFormats(locale, currency).money(text)
        }
        return `${decimalOf(text)} ${currency}`
    }

    function date(value: XmlInvoiceValue | undefined) {
        const text = plain(value)
        return text !== undefined && isCalendarDate(text)
            ? formatInvoiceDate(locale, text)
            : text
    }

    function period(value: XmlInvoicePeriod | undefined) {
        const start = date(value?.start)
        const end = date(value?.end)
        if (start !== undefined && end !== undefined) return `${start} – ${end}`
        if (start !== undefined) return `${labels.from} ${start}`
        return end === undefined ? undefined : `${labels.until} ${end}`
    }

    function code(
        value: XmlInvoiceValue | undefined,
        names: Readonly<Record<string, string>>,
    ) {
        const text = plain(value)
        return text === undefined
            ? undefined
            : named(text, codeName(names, text))
    }

    function country(value: XmlInvoiceValue | undefined) {
        const text = plain(value)
        return text === undefined
            ? undefined
            : named(text, displayName(locale, 'region', text))
    }

    function identifier(
        value: XmlInvoiceIdentifier | undefined,
        version?: XmlInvoiceValue,
    ) {
        const text = plain(value)
        const scheme = joined(' ', plain(value?.scheme), plain(version))
        return text !== undefined && scheme !== undefined
            ? `${text} (${labels.scheme} ${scheme})`
            : text
    }

    function account(value: XmlInvoiceValue | undefined) {
        const text = plain(value)
        return text === undefined ? undefined : formatAccount(text)
    }

    function described(
        description: XmlInvoiceValue | undefined,
        codeValue: XmlInvoiceValue | undefined,
    ) {
        const text = plain(description)
        const codeText = plain(codeValue)
        return text !== undefined && codeText !== undefined
            ? `${text} (${codeText})`
            : (text ?? codeText)
    }

    function quantity(value: XmlInvoiceQuantity | undefined) {
        const number = plain(value)
        if (number === undefined) return undefined
        const unit = plain(value?.unitCode)
        return joined(
            ' ',
            decimal(value),
            unit === undefined
                ? undefined
                : named(
                      unit,
                      unitName(labels.language, labels.units, unit, number),
                  ),
        )
    }

    /** The net price per base quantity where that is not one. */
    function price(value: XmlInvoicePrice) {
        const base = quantity(value.baseQuantity)
        const perOne =
            base === undefined || Number(value.baseQuantity?.value) === 1
        return joined(
            ` ${labels.per} `,
            money(value.netPrice),
            perOne ? undefined : base,
        )
    }

    /**
     * The name of the VAT category, with its rate where the category has
     * one: the rate alone for the standard rate.
     */
    function tax(value: XmlInvoiceTax | undefined) {
        const category = plain(value?.category)
        const rateText = rate(value?.rate)
        const zero = Number(value?.rate?.value) === 0
        if (category === 'S' && rateText !== undefined) return rateText
        const name =
            category === undefined
                ? undefined
                : (codeName(labels.taxCategories, category) ?? category)
        return joined(' ', name, zero ? undefined : rateText)
    }

    /** A percentage of a base amount. */
    function basis(entry: XmlInvoiceAllowanceCharge) {
        return joined(
            ` ${labels.of} `,
            rate(entry.percentage),
            money(entry.baseAmount),
        )
    }

    return {
        plain,
        decimal,
        rate,
        money,
        date,
        period,
        code,
        country,
        identifier,
        account,
        described,
        quantity,
        price,
        tax,
        basis,
    }
}
