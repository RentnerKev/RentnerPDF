// The rows of the line items and of the allowances and charges.
import type {
    XmlInvoiceAllowanceCharge,
    XmlInvoiceLine,
    XmlInvoicePrice,
    XmlInvoiceTax,
} from '../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerText } from '../PdfViewer/Types/viewer-language.types.ts'
import { field, fields } from './invoice-fields.ts'
import {
    countryText,
    describedText,
    identifierText,
    joinedText,
    periodText,
    plainText,
    quantityText,
    rateText,
    type amountText,
} from './invoice-text.ts'
import type {
    InvoiceAllowanceChargeRow,
    InvoiceLineRow,
    InvoiceText,
} from './Types/invoice-view.types.ts'

type Money = (
    amount: Parameters<typeof amountText>[1],
) => InvoiceText | undefined

/**
 * The VAT category code and rate, such as `S 19%`. The VAT breakdown names
 * the categories.
 */
function taxText(text: ViewerText, tax: XmlInvoiceTax | undefined) {
    return joinedText(' ', plainText(tax?.category), rateText(text, tax?.rate))
}

/** A percentage of a base amount. */
function basisText(
    text: ViewerText,
    entry: XmlInvoiceAllowanceCharge,
    money: Money,
) {
    return joinedText(
        ` ${text('percentageOf', 'of')} `,
        rateText(text, entry.percentage),
        money(entry.baseAmount),
    )
}

/** The net price per base quantity where that is not one. */
function priceText(text: ViewerText, price: XmlInvoicePrice, money: Money) {
    const base = quantityText(text, price.baseQuantity)
    const perOne = !base || Number(price.baseQuantity?.value) === 1
    return joinedText(
        ` ${text('per', 'per')} `,
        money(price.netPrice),
        perOne ? undefined : base,
    )
}

function allowanceChargeFields(
    text: ViewerText,
    label: string,
    entries: readonly XmlInvoiceAllowanceCharge[],
    money: Money,
) {
    return entries.map((entry) =>
        field(
            label,
            money(entry.amount),
            describedText(entry.reason, entry.reasonCode),
            basisText(text, entry, money),
        ),
    )
}

export function lineRow(
    text: ViewerText,
    line: XmlInvoiceLine,
    money: Money,
): InvoiceLineRow {
    const { item, price, tax } = line
    return {
        id: plainText(line.id),
        name: plainText(item?.name),
        quantity: quantityText(text, line.quantity),
        price: priceText(text, price, money),
        vat: taxText(text, tax),
        netAmount: money(line.netAmount),
        details: fields([
            field(
                text('itemDescription', 'Description'),
                plainText(item?.description),
            ),
            field(text('note', 'Note'), plainText(line.note)),
            field(
                text('sellerItemId', "Seller's item ID"),
                plainText(item?.sellerId),
            ),
            field(
                text('buyerItemId', "Buyer's item ID"),
                plainText(item?.buyerId),
            ),
            field(
                text('standardId', 'Standard ID'),
                identifierText(text, item?.standardId),
            ),
            field(
                text('classification', 'Classification'),
                ...(item?.classifications ?? []).map((classification) =>
                    identifierText(
                        text,
                        classification,
                        classification.schemeVersion,
                    ),
                ),
            ),
            field(
                text('originCountry', 'Country of origin'),
                countryText(text, item?.originCountry),
            ),
            field(
                text('attribute', 'Attribute'),
                ...(item?.attributes ?? []).map((attribute) =>
                    joinedText(
                        ': ',
                        plainText(attribute.name),
                        plainText(attribute.value),
                    ),
                ),
            ),
            field(
                text('invoicingPeriod', 'Invoicing period'),
                periodText(text, line.period),
            ),
            field(
                text('orderLine', 'Order line'),
                plainText(line.orderLineReference),
            ),
            field(
                text('accountingReference', 'Accounting reference'),
                plainText(line.buyerAccountingReference),
            ),
            field(
                text('objectId', 'Object identifier'),
                identifierText(text, line.objectId),
            ),
            field(text('grossPrice', 'Gross price'), money(price.grossPrice)),
            field(
                text('priceDiscount', 'Price discount'),
                money(price.discount),
            ),
            field(
                text('exempt', 'VAT exemption'),
                describedText(tax?.exemptionReason, tax?.exemptionReasonCode),
            ),
            ...allowanceChargeFields(
                text,
                text('allowance', 'Allowance'),
                line.allowances,
                money,
            ),
            ...allowanceChargeFields(
                text,
                text('charge', 'Charge'),
                line.charges,
                money,
            ),
        ]),
    }
}

export function allowanceChargeRow(
    text: ViewerText,
    kind: string,
    entry: XmlInvoiceAllowanceCharge,
    money: Money,
): InvoiceAllowanceChargeRow {
    return {
        kind,
        reason: describedText(entry.reason, entry.reasonCode),
        basis: basisText(text, entry, money),
        vat: taxText(text, entry.tax),
        amount: money(entry.amount),
    }
}
