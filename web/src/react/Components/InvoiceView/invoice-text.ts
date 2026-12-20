// Values of the invoice as the view shows them: formatted for reading, each
// with the text of its XML. A value that does not fit its format, such as an
// amount that is no decimal number, is shown as the XML has it.
import {
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from '../../../invoice/format.ts'
import type {
    XmlInvoiceAmount,
    XmlInvoiceIdentifier,
    XmlInvoicePeriod,
    XmlInvoiceQuantity,
    XmlInvoiceValue,
} from '../../../invoice/Types/xml-invoice.ts'
import { codeName, displayName, unitNames } from './invoice-codes.ts'
import type { InvoiceText } from './Types/invoice-view.ts'

/** The viewer's texts are English, and so are its numbers and dates. */
const locale = 'en'
const decimalPattern = /^[+-]?\d+(?:\.\d+)?$/
const datePattern = /^\d{4}-\d{2}-\d{2}$/
const ibanPattern = /^[A-Z]{2}\d{2}[A-Z\d]{11,30}$/

type Present<T> = T & { readonly value: string }

const isPresent = <T extends XmlInvoiceValue>(
    value: T | undefined,
): value is Present<T> => !!value?.value

/** A value as it is, or undefined for an absent or empty one. */
export const plainText = (
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined =>
    isPresent(value)
        ? { shown: value.value, original: value.text.trim() }
        : undefined

/** The values that exist, joined. */
export function joinedText(
    separator: string,
    ...parts: readonly (InvoiceText | undefined)[]
): InvoiceText | undefined {
    const present = parts.filter((part) => part !== undefined)
    return present.length === 0
        ? undefined
        : {
              shown: present.map(({ shown }) => shown).join(separator),
              original: present.map(({ original }) => original).join(separator),
          }
}

/** Groups thousands and keeps every digit, or undefined for no decimal. */
const decimalText = (value: string): string | undefined =>
    decimalPattern.test(value)
        ? // The decimal format does not use the currency.
          invoiceNumberFormats(locale, 'XXX').decimal(value)
        : undefined

/** An exact decimal number, such as a quantity. */
export const numberText = (
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined => {
    const text = plainText(value)
    return text && { ...text, shown: decimalText(text.shown) ?? text.shown }
}

/** A percentage, such as a VAT rate. */
export function rateText(
    rate: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(rate)
    if (text === undefined || decimalText(text.shown) === undefined) return text
    const percent = invoiceRateFormat(
        locale,
        (value) => decimalText(value) ?? value,
    )
    return { ...text, shown: percent(text.shown) }
}

/**
 * An amount in its own currency or else in the invoice currency. The
 * original value names the currency only where the element does.
 */
export function amountText(
    amount: XmlInvoiceAmount | undefined,
    invoiceCurrency: string | undefined,
): InvoiceText | undefined {
    if (!isPresent(amount)) return undefined
    const own = plainText(amount.currency)
    const text = amount.text.trim()
    const original = own === undefined ? text : `${text} ${own.original}`
    const currency = own?.shown ?? invoiceCurrency
    const number = decimalText(amount.value)
    const shown =
        number === undefined
            ? original
            : currency === undefined
              ? number
              : /^[A-Z]{3}$/.test(currency)
                ? invoiceNumberFormats(locale, currency).money(amount.value)
                : `${number} ${currency}`
    return { shown, original }
}

const isCalendarDate = (value: string): boolean =>
    datePattern.test(value) &&
    !Number.isNaN(Date.parse(value)) &&
    new Date(value).toISOString().startsWith(value)

/** A calendar date, such as `Dec 18, 2026` for `20261218`. */
export function dateText(
    date: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(date)
    return text && isCalendarDate(text.shown)
        ? { ...text, shown: formatInvoiceDate(locale, text.shown) }
        : text
}

/** The dates of a period, or the one that it has. */
export function periodText(
    period: XmlInvoicePeriod | undefined,
): InvoiceText | undefined {
    const start = dateText(period?.start)
    const end = dateText(period?.end)
    if (start === undefined || end === undefined) {
        const [prefix, date] = start ? ['from ', start] : ['until ', end]
        return date && { ...date, shown: prefix + date.shown }
    }
    return joinedText(' – ', start, end)
}

/** A code with the name beside it, or alone where the table has none. */
export function codeText(
    value: XmlInvoiceValue | undefined,
    names: Readonly<Record<string, string>>,
): InvoiceText | undefined {
    const text = plainText(value)
    return text && named(text, codeName(names, text.shown))
}

/** A code with its name beside it. */
const named = (text: InvoiceText, name: string | undefined): InvoiceText =>
    name === undefined ? text : { ...text, shown: `${name} (${text.shown})` }

const namedText = (
    type: 'region' | 'currency',
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined => {
    const text = plainText(value)
    return text && named(text, displayName(type, text.shown))
}

/** A country code with the name of the country. */
export const countryText = (value: XmlInvoiceValue | undefined) =>
    namedText('region', value)

/** A currency code with the name of the currency. */
export const currencyText = (value: XmlInvoiceValue | undefined) =>
    namedText('currency', value)

/** A quantity and its unit of measure. */
export function quantityText(
    quantity: XmlInvoiceQuantity | undefined,
): InvoiceText | undefined {
    const number = numberText(quantity)
    return (
        number &&
        joinedText(' ', number, codeText(quantity?.unitCode, unitNames))
    )
}

/** An identifier and its scheme, with the version of a classification list. */
export function identifierText(
    identifier: XmlInvoiceIdentifier | undefined,
    version?: XmlInvoiceValue,
): InvoiceText | undefined {
    const text = plainText(identifier)
    const scheme = joinedText(
        ' ',
        plainText(identifier?.scheme),
        plainText(version),
    )
    return text && scheme
        ? {
              shown: `${text.shown} (scheme ${scheme.shown})`,
              original: `${text.original} ${scheme.original}`,
          }
        : text
}

/** An account identifier, an IBAN in groups of four characters. */
export function accountText(
    account: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(account)
    return text && ibanPattern.test(text.shown)
        ? { ...text, shown: text.shown.replace(/(.{4})(?=.)/g, '$1 ') }
        : text
}

/** A text and its code, such as a reason or an exemption. */
export function describedText(
    description: XmlInvoiceValue | undefined,
    code: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(description)
    const codeValue = plainText(code)
    return text && codeValue
        ? {
              shown: `${text.shown} (${codeValue.shown})`,
              original: `${text.original} ${codeValue.original}`,
          }
        : (text ?? codeValue)
}
