// The values of an invoice XML that the invoice components do not show,
// grouped for the generic sections of the PDF view. Each group and field
// keeps to what the invoice contains.
import type { InvoiceLabels } from './labels.ts'
import { cityLine } from './presentation.ts'
import type {
    XmlInvoice,
    XmlInvoiceAddress,
    XmlInvoiceAllowanceCharge,
    XmlInvoiceLine,
    XmlInvoiceParty,
} from './Types/xml-invoice.types.ts'
import type {
    XmlInvoiceDetails,
    XmlInvoiceField,
    XmlInvoiceFieldGroup,
    XmlInvoiceText,
} from './Types/xml-invoice-view.types.ts'
import { joined, present } from './xml-invoice-text.ts'

/** A field with the values that exist, or undefined without any. */
export function field(
    label: string,
    ...values: readonly (string | undefined)[]
): XmlInvoiceField | undefined {
    const lines = present(values)
    return lines.length === 0 ? undefined : { label, values: lines }
}

function fields(
    list: readonly (XmlInvoiceField | undefined)[],
): readonly XmlInvoiceField[] {
    return list.filter((entry) => entry !== undefined)
}

function group(
    title: string,
    list: readonly (XmlInvoiceField | undefined)[],
): XmlInvoiceFieldGroup | undefined {
    const shown = fields(list)
    return shown.length === 0 ? undefined : { title, fields: shown }
}

function groups(
    list: readonly (XmlInvoiceFieldGroup | undefined)[],
): readonly XmlInvoiceFieldGroup[] {
    return list.filter((entry) => entry !== undefined)
}

/**
 * The lines of an address: the postal code and city in the order of the
 * invoice components, then the subdivision and the country.
 */
export function addressLines(
    address: XmlInvoiceAddress | undefined,
    text: XmlInvoiceText,
    locale: string,
): readonly (string | undefined)[] {
    const postalCode = text.plain(address?.postalCode)
    const city = text.plain(address?.city)
    const countryCode = text.plain(address?.countryCode)
    return [
        text.plain(address?.line1),
        text.plain(address?.line2),
        text.plain(address?.line3),
        postalCode !== undefined && city !== undefined
            ? cityLine(
                  { postalCode, city, countryCode: countryCode ?? '' },
                  locale,
              )
            : (postalCode ?? city),
        text.plain(address?.subdivision),
        text.country(address?.countryCode),
    ]
}

/** The fields of a party without a component of its own. */
function partyGroup(
    title: string,
    party: XmlInvoiceParty | undefined,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
    locale: string,
) {
    return group(title, [
        field(labels.partyName, text.plain(party?.name)),
        field(labels.tradingName, text.plain(party?.tradingName)),
        field(labels.address, ...addressLines(party?.address, text, locale)),
        field(
            labels.identifier,
            ...(party?.ids ?? []).map((id) => text.identifier(id)),
        ),
        field(labels.vatId, text.plain(party?.vatId)),
        field(labels.taxRegistrationId, text.plain(party?.taxRegistrationId)),
        field(
            labels.legalRegistrationId,
            text.identifier(party?.legalRegistrationId),
        ),
        field(
            labels.legalInformation,
            text.plain(party?.additionalLegalInformation),
        ),
        field(
            labels.electronicAddress,
            text.identifier(party?.electronicAddress),
        ),
        field(
            labels.contact,
            text.plain(party?.contact?.name),
            text.plain(party?.contact?.telephone),
            text.plain(party?.contact?.email),
        ),
    ])
}

/** An allowance or charge: amount, reason, percentage of a base and VAT. */
export function allowanceChargeField(
    label: string,
    entry: XmlInvoiceAllowanceCharge,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
) {
    return field(
        label,
        text.money(entry.amount),
        text.described(entry.reason, entry.reasonCode),
        text.basis(entry),
        entry.tax === undefined
            ? undefined
            : joined(' ', labels.tax, text.tax(entry.tax)),
    )
}

/** What the line item table has no column for. */
function lineGroup(
    line: XmlInvoiceLine,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
) {
    const { item, price, tax } = line
    return group(
        joined(
            ': ',
            joined(' ', labels.position, text.plain(line.id)),
            text.plain(item?.name),
        ) ?? labels.position,
        [
            field(labels.itemDescription, text.plain(item?.description)),
            field(labels.note, text.plain(line.note)),
            field(labels.sellerItemId, text.plain(item?.sellerId)),
            field(labels.buyerItemId, text.plain(item?.buyerId)),
            field(labels.standardId, text.identifier(item?.standardId)),
            field(
                labels.classification,
                ...(item?.classifications ?? []).map((classification) =>
                    text.identifier(
                        classification,
                        classification.schemeVersion,
                    ),
                ),
            ),
            field(labels.originCountry, text.country(item?.originCountry)),
            field(
                labels.attribute,
                ...(item?.attributes ?? []).map((attribute) =>
                    joined(
                        ': ',
                        text.plain(attribute.name),
                        text.plain(attribute.value),
                    ),
                ),
            ),
            field(labels.invoicingPeriod, text.period(line.period)),
            field(labels.orderLine, text.plain(line.orderLineReference)),
            field(
                labels.accountingReference,
                text.plain(line.buyerAccountingReference),
            ),
            field(labels.objectId, text.identifier(line.objectId)),
            field(labels.grossPrice, text.money(price.grossPrice)),
            field(labels.priceDiscount, text.money(price.discount)),
            field(
                labels.exempt,
                text.described(tax?.exemptionReason, tax?.exemptionReasonCode),
            ),
            ...line.allowances.map((entry) =>
                allowanceChargeField(labels.allowance, entry, text, labels),
            ),
            ...line.charges.map((entry) =>
                allowanceChargeField(labels.charge, entry, text, labels),
            ),
        ],
    )
}

/** The generic sections of the PDF view of `invoice`. */
export function xmlInvoiceDetails(
    invoice: XmlInvoice,
    text: XmlInvoiceText,
    labels: InvoiceLabels,
    locale: string,
): XmlInvoiceDetails {
    const { delivery } = invoice
    return {
        document: groups([
            group(labels.document, [
                field(
                    labels.documentType,
                    text.code(invoice.typeCode, labels.documentTypes),
                ),
                field(
                    labels.invoicingPeriod,
                    text.period(invoice.invoicingPeriod),
                ),
                field(labels.taxPointDate, text.date(invoice.taxPointDate)),
                field(
                    labels.taxPointDateCode,
                    text.plain(invoice.taxPointDateCode),
                ),
                field(labels.currency, text.plain(invoice.currency)),
                field(labels.taxCurrency, text.plain(invoice.taxCurrency)),
                field(
                    labels.profile,
                    invoice.profile,
                    text.plain(invoice.specificationId),
                ),
                field(
                    labels.businessProcess,
                    text.plain(invoice.businessProcessId),
                ),
                field(labels.syntax, labels.syntaxes[invoice.syntax]),
            ]),
            group(labels.references, [
                field(labels.project, text.plain(invoice.projectReference)),
                field(labels.contract, text.plain(invoice.contractReference)),
                field(
                    labels.purchaseOrder,
                    text.plain(invoice.purchaseOrderReference),
                ),
                field(
                    labels.salesOrder,
                    text.plain(invoice.salesOrderReference),
                ),
                field(
                    labels.receivingAdvice,
                    text.plain(invoice.receivingAdviceReference),
                ),
                field(
                    labels.despatchAdvice,
                    text.plain(invoice.despatchAdviceReference),
                ),
                field(
                    labels.tenderOrLot,
                    text.plain(invoice.tenderOrLotReference),
                ),
                field(
                    labels.invoicedObject,
                    text.identifier(invoice.invoicedObjectId),
                ),
                field(
                    labels.accountingReference,
                    text.plain(invoice.buyerAccountingReference),
                ),
                field(
                    labels.precedingInvoice,
                    ...invoice.precedingInvoices.map((preceding) =>
                        joined(
                            ` ${labels.dated} `,
                            text.plain(preceding.number),
                            text.date(preceding.issueDate),
                        ),
                    ),
                ),
                ...invoice.supportingDocuments.map((document) =>
                    field(
                        labels.supportingDocument,
                        joined(
                            ': ',
                            text.plain(document.id),
                            text.plain(document.description),
                        ),
                        text.plain(document.uri),
                        joined(
                            ', ',
                            text.plain(document.attachment?.filename),
                            text.plain(document.attachment?.mimeCode),
                        ),
                    ),
                ),
            ]),
            group(labels.delivery, [
                field(labels.deliverTo, text.plain(delivery?.partyName)),
                field(labels.location, text.identifier(delivery?.locationId)),
                field(labels.deliveryDate, text.date(delivery?.date)),
                field(
                    labels.address,
                    ...addressLines(delivery?.address, text, locale),
                ),
            ]),
        ]),
        allowanceCharges: fields([
            ...invoice.allowances.map((entry) =>
                allowanceChargeField(labels.allowance, entry, text, labels),
            ),
            ...invoice.charges.map((entry) =>
                allowanceChargeField(labels.charge, entry, text, labels),
            ),
        ]),
        parties: groups([
            partyGroup(labels.payee, invoice.payee, text, labels, locale),
            partyGroup(
                labels.taxRepresentative,
                invoice.taxRepresentative,
                text,
                labels,
                locale,
            ),
        ]),
        lines: groups(
            invoice.lines.map((line) => lineGroup(line, text, labels)),
        ),
    }
}
