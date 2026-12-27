// Values of the invoice as the view shows them: formatted for reading, each
// with the text of its XML. A value that does not fit its format, such as an
// amount that is no decimal number, is shown as the XML has it.
import {
    displayName,
    formatAccount,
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
} from '../../../invoice/Types/xml-invoice.types.ts'
import { unitName, unitNames } from '../../../invoice/unit-names.ts'
import type {
    PdfViewerCodeNames,
    ViewerText,
} from '../PdfViewer/Types/viewer-language.types.ts'
import { codeName } from './invoice-codes.ts'
import type { InvoiceText } from './Types/invoice-view.types.ts'

const decimalPattern = /^[+-]?\d+(?:\.\d+)?$/
const datePattern = /^\d{4}-\d{2}-\d{2}$/

type Present<T> = T & { readonly value: string }

function isPresent<T extends XmlInvoiceValue>(
    value: T | undefined,
): value is Present<T> {
    return !!value?.value
}

/** A value as it is, or undefined for an absent or empty one. */
export function plainText(
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    return isPresent(value)
        ? { shown: value.value, original: value.text.trim() }
        : undefined
}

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
function decimalText(locale: string, value: string): string | undefined {
    return decimalPattern.test(value)
        ? // The decimal format does not use the currency.
          invoiceNumberFormats(locale, 'XXX').decimal(value)
        : undefined
}

/** An exact decimal number, such as a quantity. */
function numberText(
    { locale }: ViewerText,
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(value)
    return (
        text && {
            ...text,
            shown: decimalText(locale, text.shown) ?? text.shown,
        }
    )
}

/** A percentage, such as a VAT rate. */
export function rateText(
    { locale }: ViewerText,
    rate: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(rate)
    if (text === undefined || decimalText(locale, text.shown) === undefined)
        return text
    const percent = invoiceRateFormat(
        locale,
        (value) => decimalText(locale, value) ?? value,
    )
    return { ...text, shown: percent(text.shown) }
}

/**
 * An amount in its own currency or else in the invoice currency. The
 * original value names the currency only where the element does.
 */
export function amountText(
    { locale }: ViewerText,
    amount: XmlInvoiceAmount | undefined,
    invoiceCurrency: string | undefined,
): InvoiceText | undefined {
    if (!isPresent(amount)) return undefined
    const own = plainText(amount.currency)
    const text = amount.text.trim()
    const original = own === undefined ? text : `${text} ${own.original}`
    const currency = own?.shown ?? invoiceCurrency
    const number = decimalText(locale, amount.value)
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

function isCalendarDate(value: string): boolean {
    return (
        datePattern.test(value) &&
        !Number.isNaN(Date.parse(value)) &&
        new Date(value).toISOString().startsWith(value)
    )
}

/** A calendar date, such as `Dec 18, 2026` for `20261218`. */
export function dateText(
    { locale }: ViewerText,
    date: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(date)
    return text && isCalendarDate(text.shown)
        ? { ...text, shown: formatInvoiceDate(locale, text.shown) }
        : text
}

/** The dates of a period, or the one that it has. */
export function periodText(
    text: ViewerText,
    period: XmlInvoicePeriod | undefined,
): InvoiceText | undefined {
    const start = dateText(text, period?.start)
    const end = dateText(text, period?.end)
    if (start && end) return joinedText(' – ', start, end)
    const [prefix, date] = start
        ? [text('from', 'from'), start]
        : [text('until', 'until'), end]
    return date && { ...date, shown: `${prefix} ${date.shown}` }
}

/** A code with its name beside it. */
function named(text: InvoiceText, name: string | undefined): InvoiceText {
    return name === undefined
        ? text
        : { ...text, shown: `${name} (${text.shown})` }
}

/**
 * A code with the name beside it that the first table has for it, or alone
 * where none does.
 */
export function codeText(
    value: XmlInvoiceValue | undefined,
    ...tables: readonly (PdfViewerCodeNames | undefined)[]
): InvoiceText | undefined {
    const text = plainText(value)
    return text && named(text, codeName(text.shown, ...tables))
}

/** A code with the name that the browser has for it. */
function displayText(
    { locale }: ViewerText,
    type: 'region' | 'currency',
    value: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(value)
    return text && named(text, displayName(locale, type, text.shown))
}

/** A country code with the name of the country. */
export function countryText(
    text: ViewerText,
    value: XmlInvoiceValue | undefined,
) {
    return displayText(text, 'region', value)
}

/** A currency code with the name of the currency. */
export function currencyText(
    text: ViewerText,
    value: XmlInvoiceValue | undefined,
) {
    return displayText(text, 'currency', value)
}

/**
 * A quantity and its unit of measure. A unit without a name in the language
 * of the viewer has the English one, with the plural forms of English.
 */
export function quantityText(
    text: ViewerText,
    quantity: XmlInvoiceQuantity | undefined,
): InvoiceText | undefined {
    const number = numberText(text, quantity)
    const unit = plainText(quantity?.unitCode)
    if (!number || !unit) return number
    const { language, locale } = text
    const name =
        unitName(locale, language.units, unit.shown, number.original) ??
        unitName('en', unitNames, unit.shown, number.original)
    return joinedText(' ', number, named(unit, name))
}

/** An identifier and its scheme, with the version of a classification list. */
export function identifierText(
    text: ViewerText,
    identifier: XmlInvoiceIdentifier | undefined,
    version?: XmlInvoiceValue,
): InvoiceText | undefined {
    const id = plainText(identifier)
    const scheme = joinedText(
        ' ',
        plainText(identifier?.scheme),
        plainText(version),
    )
    return id && scheme
        ? {
              shown: `${id.shown} (${text('scheme', 'scheme')} ${scheme.shown})`,
              original: `${id.original} ${scheme.original}`,
          }
        : id
}

/** An account identifier, an IBAN in groups of four characters. */
export function accountText(
    account: XmlInvoiceValue | undefined,
): InvoiceText | undefined {
    const text = plainText(account)
    return text && { ...text, shown: formatAccount(text.shown) }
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
