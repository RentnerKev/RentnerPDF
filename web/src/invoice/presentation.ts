import type { DataTableAttributes } from '../components/Types/props.ts'
import {
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from './format.ts'
import { invoiceLabels } from './labels.ts'
import type { InvoiceAddress } from './Types/invoice.ts'
import type {
    InvoiceAmountProps,
    InvoiceComponentProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoicePartyProps,
    InvoicePresentation,
    InvoiceTotalRow,
} from './Types/presentation.ts'

const label = (name: string, value: string | undefined): string | undefined =>
    value === undefined ? undefined : `${name}: ${value}`

const isString = (value: string | undefined): value is string =>
    value !== undefined

// The address country decides whether the postal code precedes the city
// ("10115 Berlin") or follows it ("London SW1A 1AA"). Other countries keep
// the order of the document language.
const postalCodeFirst: ReadonlySet<string> = new Set([
    'AD',
    'AT',
    'BE',
    'BG',
    'CH',
    'CY',
    'CZ',
    'DE',
    'DK',
    'EE',
    'ES',
    'FI',
    'FR',
    'GR',
    'HR',
    'IS',
    'IT',
    'LI',
    'LT',
    'LU',
    'MC',
    'NL',
    'NO',
    'PL',
    'PT',
    'RO',
    'SE',
    'SI',
    'SK',
    'SM',
    'VA',
])
const cityFirst: ReadonlySet<string> = new Set([
    'AU',
    'CA',
    'GB',
    'IE',
    'LV',
    'MT',
    'NZ',
    'US',
])

function cityLine(
    { city, postalCode, countryCode }: InvoiceAddress,
    locale: string,
): string {
    const postalFirst =
        postalCodeFirst.has(countryCode) ||
        (!cityFirst.has(countryCode) &&
            new Intl.Locale(locale).language === 'de')
    return postalFirst ? `${postalCode} ${city}` : `${city} ${postalCode}`
}

export function partyLines(
    { invoice, locale }: InvoicePresentation,
    { party }: InvoicePartyProps,
): string[] {
    const labels = invoiceLabels(locale)
    const detail = invoice[party]
    const { address, contact } = detail
    return [
        labels[party],
        detail.name,
        address.line1,
        address.line2,
        cityLine(address, locale),
        address.countryCode,
        label(labels.vatId, detail.vatId),
        label(
            labels.taxRegistrationId,
            party === 'seller' ? invoice.seller.taxRegistrationId : undefined,
        ),
        label(labels.legalRegistrationId, detail.legalRegistrationId),
        contact?.name,
        contact?.telephone,
        contact?.email,
        party === 'buyer'
            ? label(labels.buyerReference, invoice.buyerReference)
            : undefined,
    ].filter(isString)
}

export function lineTable(
    { invoice, locale }: InvoicePresentation,
    { className }: InvoiceComponentProps,
): DataTableAttributes<InvoiceLineRow, never> {
    const labels = invoiceLabels(locale)
    const { decimal, money } = invoiceNumberFormats(locale, invoice.currency)
    const percent = invoiceRateFormat(locale, decimal)
    return {
        className,
        headerClassName: 'font-bold',
        data: invoice.lines.map((line) => ({
            id: line.id,
            name: line.name,
            quantity: `${decimal(line.quantity)} ${line.unitCode}`,
            unitPrice: money(line.unitPrice),
            tax:
                line.tax.category === 'S'
                    ? percent(line.tax.rate)
                    : labels.taxCategories[line.tax.category],
            netAmount: money(line.netAmount),
        })),
        columns: [
            { key: 'id', header: labels.position },
            { key: 'name', header: labels.name, width: '1fr' },
            { key: 'quantity', header: labels.quantity, align: 'right' },
            { key: 'unitPrice', header: labels.unitPrice, align: 'right' },
            { key: 'tax', header: labels.tax, align: 'right' },
            { key: 'netAmount', header: labels.netAmount, align: 'right' },
        ],
    }
}

export function totalsTable(
    { invoice, locale }: InvoicePresentation,
    { className }: InvoiceComponentProps,
): DataTableAttributes<InvoiceTotalRow, never> {
    const labels = invoiceLabels(locale)
    const { decimal, money } = invoiceNumberFormats(locale, invoice.currency)
    const percent = invoiceRateFormat(locale, decimal)
    const { totals } = invoice
    const amountRow = (title: string, value: string): InvoiceTotalRow => ({
        label: title,
        amount: money(value),
    })
    const data = [amountRow(labels.lineNetAmount, totals.lineNetAmount)]
    if (invoice.allowances.length > 0) {
        data.push(amountRow(labels.allowanceTotal, totals.allowanceTotal))
    }
    data.push(amountRow(labels.taxExclusive, totals.taxExclusive))
    for (const subtotal of invoice.taxBreakdown) {
        const { category, rate } = subtotal.tax
        const description =
            category === 'S'
                ? `${labels.tax} ${percent(rate)}`
                : labels.taxCategories[category]
        data.push(amountRow(description, subtotal.taxAmount))
    }
    data.push(
        amountRow(labels.taxTotal, totals.taxTotal),
        amountRow(labels.taxInclusive, totals.taxInclusive),
        amountRow(labels.payableAmount, totals.payableAmount),
    )
    return {
        className,
        data,
        columns: [
            { key: 'label', width: '1fr' },
            { key: 'amount', align: 'right' },
        ],
    }
}

export function paymentLines({
    invoice,
    locale,
}: InvoicePresentation): string[] {
    const labels = invoiceLabels(locale)
    const { dueDate, paymentTerms, payment } = invoice
    return [
        paymentTerms,
        dueDate === undefined
            ? undefined
            : label(labels.dueDate, formatInvoiceDate(locale, dueDate)),
        label(labels.accountName, payment?.accountName),
        label('IBAN', payment?.iban),
        label('BIC', payment?.bic),
        label(labels.paymentReference, payment?.reference),
    ].filter(isString)
}

export function noteLines({ invoice, locale }: InvoicePresentation): string[] {
    const labels = invoiceLabels(locale)
    const notes = new Set(invoice.notes)
    for (const { tax } of invoice.taxBreakdown) {
        if (tax.category === 'AE') notes.add(labels.reverseCharge)
        if (tax.category === 'E') {
            const reason = tax.exemptionReason ?? tax.exemptionReasonCode
            notes.add(label(labels.exempt, reason) ?? labels.exempt)
        } else if (tax.category === 'AE' && tax.exemptionReason !== undefined) {
            notes.add(tax.exemptionReason)
        }
    }
    return [...notes]
}

export function amountText(
    { invoice, locale }: InvoicePresentation,
    { field = 'payableAmount' }: InvoiceAmountProps,
): string {
    return invoiceNumberFormats(locale, invoice.currency).money(
        invoice.totals[field],
    )
}

export function dateText(
    { invoice, locale }: InvoicePresentation,
    { field = 'issueDate' }: InvoiceDateProps,
): string | undefined {
    const date = invoice[field]
    return date === undefined ? undefined : formatInvoiceDate(locale, date)
}
