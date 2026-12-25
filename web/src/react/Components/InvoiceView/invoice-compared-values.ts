// The values of the invoice data that the comparison looks for on the pages.
import type {
    XmlInvoice,
    XmlInvoiceValue,
} from '../../../invoice/Types/xml-invoice.types.ts'
import type {
    ViewerMessage,
    ViewerText,
} from '../PdfViewer/Types/viewer-language.types.ts'
import { foldInvoiceText } from './invoice-page-text.ts'
import {
    canonicalDate,
    canonicalNumber,
    compactAccount,
} from './invoice-page-values.ts'
import {
    accountText,
    amountText,
    dateText,
    plainText,
    rateText,
} from './invoice-text.ts'
import type {
    InvoiceComparedText,
    InvoiceComparedValue,
    InvoiceLabelTarget,
    InvoiceValueKind,
} from './Types/invoice-comparison.types.ts'

/** Values of fewer letters and digits are found only beside a label. */
const shortValue = 4

const ibanPattern = /^[A-Z]{2}\d{2}[A-Z\d]{11,30}$/u

/** Whether a value is too short to look for without a label beside it. */
export function isShortValue(kind: InvoiceValueKind, value: string): boolean {
    return (
        (kind === 'identifier' || kind === 'name') &&
        (value.match(/[\p{L}\p{N}]/gu)?.length ?? 0) < shortValue
    )
}

function isZero(value: XmlInvoiceValue | undefined) {
    return canonicalNumber(value?.value ?? '') === '0'
}

/** The canonical form of a value of the XML, which the pages must match. */
export function canonical({
    kind,
    value,
}: InvoiceComparedValue): string | undefined {
    switch (kind) {
        case 'amount':
        case 'rate':
            return canonicalNumber(value)
        case 'date':
            return canonicalDate(value)
        case 'account':
            return compactAccount(foldInvoiceText(value))
        case 'identifier':
            return foldInvoiceText(value).replace(/\s+/gu, '')
        case 'name':
            return foldInvoiceText(value).replace(/\s+/gu, ' ').trim()
    }
}

/** The values of the invoice that the comparison looks for. */
export function comparedValues(invoice: XmlInvoice): InvoiceComparedValue[] {
    const values: InvoiceComparedValue[] = []
    function add(
        key: string,
        label: ViewerMessage,
        kind: InvoiceValueKind,
        target: InvoiceLabelTarget | undefined,
        xml: XmlInvoiceValue | undefined,
        text: InvoiceComparedText = () => plainText(xml),
    ) {
        if (xml?.value)
            values.push({ key, label, kind, target, value: xml.value, text })
    }
    function addDate(key: 'issueDate' | 'dueDate', label: ViewerMessage) {
        const date = invoice[key]
        add(key, label, 'date', key, date, (text) => dateText(text, date))
    }
    add(
        'number',
        (text) => text('invoiceNumber', 'Invoice number'),
        'identifier',
        'number',
        invoice.number,
    )
    addDate('issueDate', (text) => text('issueDate', 'Issue date'))
    addDate('dueDate', (text) => text('dueDate', 'Due date'))
    function addVatId(
        key: 'seller' | 'buyer' | 'taxRepresentative',
        label: ViewerMessage,
    ) {
        add(`${key}.vatId`, label, 'account', 'vatId', invoice[key]?.vatId)
    }
    function addName(key: 'seller' | 'buyer', label: ViewerMessage) {
        add(`${key}.name`, label, 'name', undefined, invoice[key]?.name)
    }
    addName('seller', (text) => text('sellerName', 'Seller name'))
    addVatId('seller', (text) => text('sellerVatId', 'Seller VAT ID'))
    addName('buyer', (text) => text('buyerName', 'Buyer name'))
    addVatId('buyer', (text) => text('buyerVatId', 'Buyer VAT ID'))
    addVatId('taxRepresentative', (text) =>
        text('taxRepresentativeVatId', 'Tax representative VAT ID'),
    )
    const ibans = invoice.payment.means
        .map((means) => means.creditTransfer?.accountId)
        .filter((account) => ibanPattern.test(account?.value ?? ''))
    ibans.forEach((account, index) =>
        add(
            `iban.${index}`,
            (text) => {
                const label = text('iban', 'IBAN')
                return ibans.length === 1 ? label : `${label} ${index + 1}`
            },
            'account',
            'iban',
            account,
            () => accountText(account),
        ),
    )
    const currency = invoice.currency?.value || undefined
    const { totals } = invoice
    function total(
        key: keyof XmlInvoice['totals'],
        label: ViewerMessage,
        target: InvoiceLabelTarget,
        isOptional?: true,
    ) {
        const value = totals[key]
        if (!isOptional || !isZero(value))
            add(`totals.${key}`, label, 'amount', target, value, (text) =>
                amountText(text, value, currency),
            )
    }
    total(
        'lineNetAmount',
        (text) => text('lineNetAmount', 'Sum of line net amounts'),
        'lineNet',
    )
    total(
        'allowanceTotal',
        (text) => text('allowanceTotal', 'Allowances'),
        'allowances',
        true,
    )
    total(
        'chargeTotal',
        (text) => text('chargeTotal', 'Charges'),
        'charges',
        true,
    )
    total(
        'taxExclusive',
        (text) => text('taxExclusive', 'Total without VAT'),
        'taxExclusive',
    )
    total('taxTotal', (text) => text('taxTotal', 'VAT'), 'taxTotal')
    total(
        'taxInclusive',
        (text) => text('taxInclusive', 'Total with VAT'),
        'taxInclusive',
    )
    total(
        'prepaidAmount',
        (text) => text('prepaidAmount', 'Paid in advance'),
        'prepaid',
        true,
    )
    total(
        'roundingAmount',
        (text) => text('roundingAmount', 'Rounding'),
        'rounding',
        true,
    )
    total(
        'payableAmount',
        (text) => text('payableAmount', 'Amount due'),
        'payable',
    )
    const rates = invoice.taxBreakdown.map(
        ({ tax }) => tax?.rate?.value || tax?.category?.value,
    )
    invoice.taxBreakdown.forEach(({ tax, taxableAmount, taxAmount }, index) => {
        const rate = rates[index]
        const category = tax?.category?.value ?? ''
        // Two breakdowns of one rate differ by their category.
        const isShared = rates.indexOf(rate) !== rates.lastIndexOf(rate)
        function at(text: ViewerText) {
            const shown = rateText(text, tax?.rate)?.shown ?? category
            return isShared && category ? `${shown} (${category})` : shown
        }
        const key = `taxBreakdown.${index}`
        if (!isZero(tax?.rate))
            add(
                `${key}.rate`,
                (text) => text('taxRate', 'VAT rate'),
                'rate',
                'rate',
                tax?.rate,
                (text) => rateText(text, tax?.rate),
            )
        add(
            `${key}.taxableAmount`,
            (text) => {
                const shown = at(text)
                return text(
                    'taxableAmountAt',
                    `Taxable amount at ${shown}`,
                    shown,
                )
            },
            'amount',
            'taxableAmount',
            taxableAmount,
            (text) => amountText(text, taxableAmount, currency),
        )
        add(
            `${key}.taxAmount`,
            (text) => {
                const shown = at(text)
                return text('taxAmountAt', `VAT at ${shown}`, shown)
            },
            'amount',
            'taxAmount',
            taxAmount,
            (text) => amountText(text, taxAmount, currency),
        )
    })
    return values
}
