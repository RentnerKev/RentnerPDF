/** @jsxImportSource react */
import { memo, type ReactElement, type ReactNode } from 'react'
import type {
    XmlInvoice,
    XmlInvoiceAmount,
    XmlInvoiceParty,
    XmlInvoiceValue,
} from '../invoice/Types/xml-invoice.ts'
import {
    useViewerInvoice,
    type ViewerInvoiceState,
} from './Hooks/useViewerInvoice.ts'
import type { ViewerInvoiceProps } from './Types/viewer.ts'
import type { ViewerPart } from './viewer-styles.ts'
import { thumbnailScroll } from './viewer-thumbnail.tsx'

const messages: Readonly<
    Record<Exclude<ViewerInvoiceState['status'], 'ready'>, string>
> = {
    loading: 'Reading the invoice data…',
    absent: 'This PDF contains no invoice data.',
    unsupported: 'The viewer cannot show this kind of invoice data.',
    unreadable: 'The invoice data of this PDF is damaged.',
    failed: 'Could not read the invoice data.',
}

/** Why the tab shows no invoice data; the file is fine in another encoding. */
const messageOf = (
    reading: Exclude<ViewerInvoiceState, { readonly status: 'ready' }>,
): string =>
    reading.status === 'unreadable' && reading.encoding !== undefined
        ? `The invoice data uses the encoding ${reading.encoding}, which is not supported.`
        : messages[reading.status]

/** Names of the codes that these invoices usually have. */
const documentTypes: Readonly<Record<string, string>> = {
    380: 'Invoice',
    381: 'Credit note',
    384: 'Corrected invoice',
    386: 'Prepayment invoice',
    389: 'Self-billed invoice',
}

/** The value of the XML, or undefined for an absent or empty one. */
const shown = (value: XmlInvoiceValue | undefined): string | undefined =>
    value?.value || undefined

/** The name of a document type code, its own entries only. */
const documentType = (code: string): string =>
    (Object.hasOwn(documentTypes, code) && documentTypes[code]) ||
    `Code ${code}`

const partyDetails = (party: XmlInvoiceParty | undefined): ReactNode => {
    const address = party?.address
    const vatId = shown(party?.vatId)
    const taxRegistrationId = shown(party?.taxRegistrationId)
    const lines = [
        shown(party?.name),
        shown(address?.line1),
        shown(address?.line2),
        shown(address?.line3),
        [shown(address?.postalCode), shown(address?.city)]
            .filter(Boolean)
            .join(' '),
        shown(address?.countryCode),
        vatId && `VAT ID ${vatId}`,
        taxRegistrationId && `Tax number ${taxRegistrationId}`,
    ].filter(Boolean)
    return (
        lines.length > 0 &&
        lines.map((line, index) => <div key={index}>{line}</div>)
    )
}

function Field({
    label,
    children,
}: {
    readonly label: string
    readonly children: ReactNode
}): ReactElement {
    return (
        <div>
            <dt>{label}</dt>
            <dd>{children || 'Not specified'}</dd>
        </div>
    )
}

function Summary({
    part,
    invoice,
}: {
    readonly part: ViewerPart
    readonly invoice: XmlInvoice
}): ReactElement {
    const { totals } = invoice
    const typeCode = shown(invoice.typeCode)
    const currency = shown(invoice.currency)
    // An amount in another currency, such as VAT, names its own.
    const amount = (value: XmlInvoiceAmount | undefined) =>
        shown(value) &&
        [shown(value), shown(value?.currency) ?? currency]
            .filter(Boolean)
            .join(' ')
    return (
        <dl {...part('invoiceData')}>
            <Field label="Invoice number">{shown(invoice.number)}</Field>
            <Field label="Document type">
                {typeCode && documentType(typeCode)}
            </Field>
            <Field label="Issue date">{shown(invoice.issueDate)}</Field>
            <Field label="Seller">{partyDetails(invoice.seller)}</Field>
            <Field label="Buyer">{partyDetails(invoice.buyer)}</Field>
            <Field label="Currency">{currency}</Field>
            <Field label="Total without VAT">
                {amount(totals.taxExclusive)}
            </Field>
            {shown(totals.taxTotal) && (
                <Field label="VAT">{amount(totals.taxTotal)}</Field>
            )}
            <Field label="Total with VAT">{amount(totals.taxInclusive)}</Field>
            {shown(totals.prepaidAmount) && (
                <Field label="Paid in advance">
                    {amount(totals.prepaidAmount)}
                </Field>
            )}
            <Field label="Amount due">{amount(totals.payableAmount)}</Field>
            <Field label="Profile">
                {invoice.profile ?? shown(invoice.specificationId)}
            </Field>
        </dl>
    )
}

/** Shows the invoice data that a Factur-X, ZUGFeRD or XRechnung file contains. */
export const ViewerInvoice = memo(function ViewerInvoice({
    part,
    document,
    onError,
}: ViewerInvoiceProps): ReactElement {
    const { state, handler } = useViewerInvoice(document, onError)
    const { invoice: reading } = state
    return (
        <>
            <div
                role="region"
                aria-label="Invoice data"
                tabIndex={0}
                style={thumbnailScroll}
            >
                {reading.status === 'ready' ? (
                    <Summary part={part} invoice={reading.invoice} />
                ) : (
                    <p role="status" {...part('sidebarMessage')}>
                        {messageOf(reading)}
                    </p>
                )}
            </div>
            {reading.file && (
                <div {...part('invoiceFooter')}>
                    <button
                        type="button"
                        {...part('button', 'downloadInvoiceButton')}
                        onClick={handler.handleDownload}
                    >
                        Download XML
                    </button>
                </div>
            )}
        </>
    )
})
