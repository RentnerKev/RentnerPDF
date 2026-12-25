import type { DataTableAttributes } from '../components/Types/props.types.ts'
import {
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from './format.ts'
import { invoiceLabels } from './labels.ts'
import type { InvoiceAddress } from './Types/invoice.types.ts'
import type {
    InvoiceAmountProps,
    InvoiceTableProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoiceModelPresentation,
    InvoicePartyProps,
    InvoicePresentation,
    InvoiceTotalRow,
} from './Types/presentation.types.ts'

function label(name: string, value: string | undefined): string | undefined {
    return value === undefined ? undefined : `${name}: ${value}`
}

function isString(value: string | undefined): value is string {
    return value !== undefined
}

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

export function cityLine(
    {
        city,
        postalCode,
        countryCode,
    }: Pick<InvoiceAddress, 'city' | 'postalCode' | 'countryCode'>,
    locale: string,
): string {
    const postalFirst =
        postalCodeFirst.has(countryCode) ||
        (!cityFirst.has(countryCode) &&
            new Intl.Locale(locale).language === 'de')
    return postalFirst ? `${postalCode} ${city}` : `${city} ${postalCode}`
}

export function partyLines(
    presentation: InvoicePresentation,
    props: InvoicePartyProps,
): string[] {
    return 'rows' in presentation
        ? [...presentation.rows[props.party]]
        : invoicePartyLines(presentation, props)
}

function invoicePartyLines(
    { invoice, locale }: InvoiceModelPresentation,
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

function invoiceLineRows({
    invoice,
    locale,
}: InvoiceModelPresentation): InvoiceLineRow[] {
    const labels = invoiceLabels(locale)
    const { decimal, money } = invoiceNumberFormats(locale, invoice.currency)
    const percent = invoiceRateFormat(locale, decimal)
    return invoice.lines.map((line) => ({
        id: line.id,
        name: line.name,
        quantity: `${decimal(line.quantity)} ${line.unitCode}`,
        unitPrice: money(line.unitPrice),
        tax:
            line.tax.category === 'S'
                ? percent(line.tax.rate)
                : labels.taxCategories[line.tax.category],
        netAmount: money(line.netAmount),
    }))
}

export function lineTable(
    presentation: InvoicePresentation,
    { className, cellClassName }: InvoiceTableProps,
): DataTableAttributes<InvoiceLineRow, never> {
    const labels = invoiceLabels(presentation.locale)
    return {
        className,
        ...(cellClassName === undefined ? {} : { cellClassName }),
        headerClassName: 'font-bold',
        data:
            'rows' in presentation
                ? presentation.rows.lines
                : invoiceLineRows(presentation),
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
    presentation: InvoicePresentation,
    { className, cellClassName }: InvoiceTableProps,
): DataTableAttributes<InvoiceTotalRow, never> {
    return {
        className,
        ...(cellClassName === undefined ? {} : { cellClassName }),
        data:
            'rows' in presentation
                ? presentation.rows.totals
                : invoiceTotalRows(presentation),
        columns: [
            { key: 'label', width: '1fr' },
            { key: 'amount', align: 'right' },
        ],
    }
}

function invoiceTotalRows({
    invoice,
    locale,
}: InvoiceModelPresentation): InvoiceTotalRow[] {
    const labels = invoiceLabels(locale)
    const { decimal, money } = invoiceNumberFormats(locale, invoice.currency)
    const percent = invoiceRateFormat(locale, decimal)
    const { totals } = invoice
    function amountRow(title: string, value: string): InvoiceTotalRow {
        return {
            label: title,
            amount: money(value),
        }
    }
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
    return data
}

export function paymentLines(presentation: InvoicePresentation): string[] {
    if ('rows' in presentation) return [...presentation.rows.payment]
    const { invoice, locale } = presentation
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

export function noteLines(presentation: InvoicePresentation): string[] {
    if ('rows' in presentation) return [...presentation.rows.notes]
    const { invoice, locale } = presentation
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
    presentation: InvoicePresentation,
    { field = 'payableAmount' }: InvoiceAmountProps,
): string {
    if ('rows' in presentation) return presentation.rows.amounts[field] ?? ''
    const { invoice, locale } = presentation
    return invoiceNumberFormats(locale, invoice.currency).money(
        invoice.totals[field],
    )
}

export function dateText(
    presentation: InvoicePresentation,
    { field = 'issueDate' }: InvoiceDateProps,
): string | undefined {
    if ('rows' in presentation) return presentation.rows.dates[field]
    const { invoice, locale } = presentation
    const date = invoice[field]
    return date === undefined ? undefined : formatInvoiceDate(locale, date)
}
