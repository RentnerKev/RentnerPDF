import type { DataTableAttributes } from '../components/Types/props.types.ts'
import {
    displayName,
    formatIban,
    formatInvoiceDate,
    invoiceNumberFormats,
    invoiceRateFormat,
} from './format.ts'
import { invoiceTypeCodes } from './codes.ts'
import { invoiceLabels, type InvoiceLabels } from './labels.ts'
import type {
    Invoice,
    InvoiceAddress,
    InvoiceLine,
    InvoiceLineAllowance,
    InvoicePeriod,
    InvoiceTaxCategory,
} from './Types/invoice.types.ts'
import type {
    InvoiceAmountProps,
    InvoiceTableProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoiceModelPresentation,
    InvoicePartyProps,
    InvoicePaymentTermsProps,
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
    const lines = shownPartyLines(presentation, party)
    // The first line names the party.
    return lines.slice(heading ? 0 : 1)
}

function shownPartyLines(
    presentation: InvoicePresentation,
    party: InvoicePartyProps['party'],
): readonly string[] {
    if ('invoice' in presentation) {
        return party === 'delivery'
            ? deliveryLines(presentation)
            : invoicePartyLines(presentation, party)
    }
    // The view of invoice XML has a section of its own for the delivery.
    return party === 'delivery' ? [] : presentation.rows[party]
}

/** The lines of an address, with the country if the invoice has several. */
export function invoiceAddressLines(
    { invoice, locale }: InvoiceModelPresentation,
    address: InvoiceAddress,
): string[] {
    const { seller, buyer, delivery } = invoice
    const countries = [seller, buyer, delivery ?? buyer].map(
        (party) => party.address.countryCode,
    )
    const { countryCode } = address
    return [
        address.line1,
        address.line2,
        cityLine(address, locale),
        countries.every((country) => country === countryCode)
            ? undefined
            : (displayName(locale, 'region', countryCode) ?? countryCode),
    ].filter(isString)
}

function deliveryLines(presentation: InvoiceModelPresentation): string[] {
    const { invoice, locale } = presentation
    const { delivery } = invoice
    if (delivery === undefined) return []
    return [
        invoiceLabels(locale).deliverTo,
        delivery.partyName ?? invoice.buyer.name,
        ...invoiceAddressLines(presentation, delivery.address),
    ]
}

function invoicePartyLines(
    presentation: InvoiceModelPresentation,
    party: 'seller' | 'buyer',
): string[] {
    const { invoice, locale } = presentation
    const labels = invoiceLabels(locale)
    const { seller } = invoice
    const detail = invoice[party]
    const { contact } = detail
    return [
        labels[party],
        detail.name,
        ...invoiceAddressLines(presentation, detail.address),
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

/** The formatted dates of a period, for example `from 01.12.2026`. */
export function periodText(
    labels: InvoiceLabels,
    start: string | undefined,
    end: string | undefined,
): string | undefined {
    if (start !== undefined && end !== undefined) return `${start} – ${end}`
    if (start !== undefined) return `${labels.from} ${start}`
    return end === undefined ? undefined : `${labels.until} ${end}`
}

/** For example "01.11.2026 – 30.11.2026". */
function periodDates(
    labels: InvoiceLabels,
    locale: string,
    period: InvoicePeriod | undefined,
): string | undefined {
    const [start, end] = [period?.start, period?.end].map(
        (date) => date && formatInvoiceDate(locale, date),
    )
    return periodText(labels, start, end)
}

/** The type and number of the invoice, for example "Credit note CN-42". */
export function titleText(
    presentation: InvoicePresentation,
): string | undefined {
    // The view of invoice XML writes its own title.
    if ('rows' in presentation) return undefined
    const { invoice, locale } = presentation
    const code = invoiceTypeCodes[invoice.type]
    return `${invoiceLabels(locale).documentTypes[code]} ${invoice.number}`
}

/**
 * The numbers of the documents that belong to the invoice, and its period,
 * each with its name.
 */
export function referenceFields({
    invoice,
    locale,
}: InvoiceModelPresentation): (readonly [string, string | undefined])[] {
    const labels = invoiceLabels(locale)
    return [
        ...invoice.precedingInvoices.map(
            ({ number, issueDate }) =>
                [
                    labels.precedingInvoice,
                    issueDate === undefined
                        ? number
                        : `${number} ${labels.dated} ${formatInvoiceDate(locale, issueDate)}`,
                ] as const,
        ),
        [labels.purchaseOrder, invoice.purchaseOrderReference],
        [labels.salesOrder, invoice.salesOrderReference],
        [labels.contract, invoice.contractReference],
        [labels.project, invoice.projectReference],
        [labels.despatchAdvice, invoice.despatchAdviceReference],
        [
            labels.invoicingPeriod,
            periodDates(labels, locale, invoice.invoicingPeriod),
        ],
    ]
}

export function referenceLines(presentation: InvoicePresentation): string[] {
    // The view of invoice XML has a section of its own for these.
    if ('rows' in presentation) return []
    return referenceFields(presentation)
        .map(([name, value]) => label(name, value))
        .filter(isString)
}

/** What a line says about its item below the name. */
function itemLines(
    line: InvoiceLine,
    labels: InvoiceLabels,
    locale: string,
): string[] {
    return [
        line.description,
        label(labels.sellerItemId, line.sellerItemId),
        label(labels.buyerItemId, line.buyerItemId),
        label(labels.standardId, line.standardId?.id),
        label(labels.invoicingPeriod, periodDates(labels, locale, line.period)),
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
            ...itemLines(line, labels, locale),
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
            (line) =>
                line.allowances.length > 0 ||
                line.charges.length > 0 ||
                itemLines(line, labels, presentation.locale).length > 0,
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

/** The first and last characters of an IBAN, for example "DE02 … 2051". */
function shortIban(iban: string): string {
    return `${iban.slice(0, 4)} … ${iban.slice(-4)}`
}

/**
 * When the amount is due, or that it will be collected. A credit note and an
 * invoice without an amount due collect nothing.
 */
function dueLine(
    { type, totals, payment }: Invoice,
    dueDate: string | undefined,
    labels: InvoiceLabels,
): string | undefined {
    const isCollected =
        payment?.meansCode === '59' &&
        type !== 'credit-note' &&
        /^[^-]*[1-9]/u.test(totals.payableAmount)
    if (!isCollected) return label(labels.dueDate, dueDate)
    return dueDate === undefined
        ? labels.collection
        : labels.collectionOn.replace('{date}', () => dueDate)
}

export function paymentLines(
    presentation: InvoicePresentation,
    { fullDebitedIban = false }: InvoicePaymentTermsProps = {},
): string[] {
    if ('rows' in presentation) return [...presentation.rows.payment]
    const { invoice, locale } = presentation
    const labels = invoiceLabels(locale)
    const { dueDate, paymentTerms, payment } = invoice
    const { iban, debitedIban } = payment ?? {}
    const showDebited = fullDebitedIban ? formatIban : shortIban
    return [
        paymentTerms,
        dueLine(invoice, dueDate && formatInvoiceDate(locale, dueDate), labels),
        label(labels.accountName, payment?.accountName),
        label('IBAN', iban && formatIban(iban)),
        label('BIC', payment?.bic),
        label(labels.mandateReference, payment?.mandateReference),
        label(labels.creditorId, payment?.creditorId),
        label(labels.debitedAccount, debitedIban && showDebited(debitedIban)),
        label(labels.paymentReference, payment?.reference),
    ].filter(isString)
}

export function noteLines(presentation: InvoicePresentation): string[] {
    if ('rows' in presentation) return [...presentation.rows.notes]
    const { invoice, locale } = presentation
    const labels = invoiceLabels(locale)
    const reasons: Partial<Record<InvoiceTaxCategory, string>> =
        labels.taxReasons
    const notes = new Set(invoice.notes)
    for (const { tax } of invoice.taxBreakdown) {
        const { exemptionReason } = tax
        const known = reasons[tax.category]
        if (known !== undefined) {
            notes.add(known)
            if (exemptionReason !== undefined) notes.add(exemptionReason)
        } else if (tax.category === 'E') {
            const reason = exemptionReason ?? tax.exemptionReasonCode
            notes.add(label(labels.exempt, reason) ?? labels.exempt)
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
