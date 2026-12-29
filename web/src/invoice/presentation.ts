import type { DataTableAttributes } from '../components/Types/props.types.ts'
import {
    displayName,
    formatIban,
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from './format.ts'
import { invoiceLabels } from './labels.ts'
import type {
    InvoiceAddress,
    InvoiceLineAllowance,
} from './Types/invoice.types.ts'
import type {
    InvoiceAmountProps,
    InvoiceTableProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoiceModelPresentation,
    InvoicePartyProps,
    InvoicePresentation,
    InvoiceTotalRow,
    InvoiceTotalsProps,
} from './Types/presentation.types.ts'
import { unitName } from './unit-names.ts'

/** Keeps the columns of the tables apart. */
const defaultCellClassName = 'px-1'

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
    { party, heading = true }: InvoicePartyProps,
): string[] {
    const lines =
        'rows' in presentation
            ? presentation.rows[party]
            : invoicePartyLines(presentation, party)
    // The first line names the party.
    return lines.slice(heading ? 0 : 1)
}

function invoicePartyLines(
    { invoice, locale }: InvoiceModelPresentation,
    party: InvoicePartyProps['party'],
): string[] {
    const labels = invoiceLabels(locale)
    const { seller, buyer } = invoice
    const detail = invoice[party]
    const { address, contact } = detail
    const isAbroad = seller.address.countryCode !== buyer.address.countryCode
    return [
        labels[party],
        detail.name,
        address.line1,
        address.line2,
        cityLine(address, locale),
        isAbroad
            ? (displayName(locale, 'region', address.countryCode) ??
              address.countryCode)
            : undefined,
        label(labels.vatId, detail.vatId),
        label(
            labels.taxRegistrationId,
            party === 'seller' ? seller.taxRegistrationId : undefined,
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
    /** For example "Loyalty discount 10%: -€25.50". */
    function allowanceLine(
        { amount, percentage, reason }: InvoiceLineAllowance,
        title: string,
        sign: '-' | '',
    ): string {
        const rate = percentage === undefined ? '' : ` ${percent(percentage)}`
        return `${reason ?? title}${rate}: ${money(sign + amount)}`
    }
    return invoice.lines.map((line) => ({
        id: line.id,
        name: [
            line.name,
            ...line.charges.map((charge) =>
                allowanceLine(charge, labels.charge, ''),
            ),
            ...line.allowances.map((allowance) =>
                allowanceLine(allowance, labels.allowance, '-'),
            ),
        ].join('\n'),
        quantity: `${decimal(line.quantity)} ${
            unitName(
                labels.language,
                labels.units,
                line.unitCode,
                line.quantity,
            ) ?? line.unitCode
        }`,
        unitPrice: money(line.unitPrice),
        tax:
            line.tax.category === 'S'
                ? percent(line.tax.rate)
                : labels.taxCategories[line.tax.category],
        netAmount: money(line.netAmount),
    }))
}

/** Puts the numbers of a row beside its first line if entries follow below it. */
function tableCells(cellClassName: string, hasEntries: boolean): string {
    return hasEntries ? `align-top ${cellClassName}` : cellClassName
}

export function lineTable(
    presentation: InvoicePresentation,
    { className, cellClassName = defaultCellClassName }: InvoiceTableProps,
): DataTableAttributes<InvoiceLineRow, never> {
    const labels = invoiceLabels(presentation.locale)
    const hasEntries =
        'invoice' in presentation &&
        presentation.invoice.lines.some(
            ({ allowances, charges }) =>
                allowances.length > 0 || charges.length > 0,
        )
    return {
        className,
        cellClassName: tableCells(cellClassName, hasEntries),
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
    {
        className,
        cellClassName = defaultCellClassName,
        allRows = false,
    }: InvoiceTotalsProps,
): DataTableAttributes<InvoiceTotalRow, never> {
    const hasEntries =
        'invoice' in presentation && presentation.invoice.charges.length > 1
    return {
        className,
        cellClassName: tableCells(cellClassName, hasEntries),
        data:
            'rows' in presentation
                ? presentation.rows.totals
                : invoiceTotalRows(presentation, allRows),
        columns: [
            { key: 'label', width: '1fr' },
            { key: 'amount', align: 'right' },
        ],
    }
}

/**
 * The totals from the lines to the amount due. Unless `allRows`, a total
 * without anything between it and the row before is left out, as it repeats
 * that amount; of the total including VAT and the amount due, the latter
 * stays.
 */
function invoiceTotalRows(
    { invoice, locale }: InvoiceModelPresentation,
    allRows: boolean,
): InvoiceTotalRow[] {
    const labels = invoiceLabels(locale)
    const { decimal, money } = invoiceNumberFormats(locale, invoice.currency)
    const percent = invoiceRateFormat(locale, decimal)
    const { allowances, charges, taxBreakdown, totals } = invoice
    function amountRow(title: string, value: string): InvoiceTotalRow {
        return {
            label: title,
            amount: money(value),
        }
    }
    /** What the charges are for, with their amounts if there are several. */
    function chargesTitle(): string {
        const reasons = charges.map(({ reason }) => reason ?? labels.charge)
        if (reasons.length === 1) return reasons.join('')
        const amounts = charges.map(
            ({ amount }, index) => `${reasons[index]}: ${money(amount)}`,
        )
        return [labels.chargeTotal, ...amounts].join('\n')
    }
    const data = [amountRow(labels.lineNetAmount, totals.lineNetAmount)]
    if (charges.length > 0)
        data.push(amountRow(chargesTitle(), totals.chargeTotal))
    if (allowances.length > 0) {
        data.push(amountRow(labels.allowanceTotal, totals.allowanceTotal))
    }
    if (allRows || charges.length > 0 || allowances.length > 0) {
        data.push(amountRow(labels.taxExclusive, totals.taxExclusive))
    }
    for (const subtotal of taxBreakdown) {
        const { category, rate } = subtotal.tax
        const description =
            category === 'S'
                ? `${labels.tax} ${percent(rate)}`
                : labels.taxCategories[category]
        data.push(amountRow(description, subtotal.taxAmount))
    }
    if (allRows || taxBreakdown.length > 1) {
        data.push(amountRow(labels.taxTotal, totals.taxTotal))
    }
    if (allRows || totals.taxInclusive !== totals.payableAmount) {
        data.push(amountRow(labels.taxInclusive, totals.taxInclusive))
    }
    if (totals.prepaidAmount !== '0.00') {
        data.push(amountRow(labels.prepaidAmount, totals.prepaidAmount))
    }
    data.push(amountRow(labels.payableAmount, totals.payableAmount))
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
        label('IBAN', payment && formatIban(payment.iban)),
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
