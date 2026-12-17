/** @jsxImportSource react */
import { memo, type ReactElement, type ReactNode } from 'react'
import type {
    InvoiceSummary,
    InvoiceSummaryParty,
} from '../invoice/Types/summary.ts'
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

/** Names of the codes that these invoices usually have. */
const documentTypes: Readonly<Record<string, string>> = {
    380: 'Invoice',
    381: 'Credit note',
    384: 'Corrected invoice',
    386: 'Prepayment invoice',
    389: 'Self-billed invoice',
}

const partyDetails = ({
    name,
    address,
    vatId,
    taxRegistrationId,
}: InvoiceSummaryParty): ReactNode => {
    const lines = [
        name,
        address.line1,
        address.line2,
        [address.postalCode, address.city].filter(Boolean).join(' '),
        address.countryCode,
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
    summary,
}: {
    readonly part: ViewerPart
    readonly summary: InvoiceSummary
}): ReactElement {
    const { profile, number, typeCode, issueDate, currency, totals } = summary
    const amount = (value: string | undefined) =>
        value && [value, currency].filter(Boolean).join(' ')
    return (
        <dl {...part('invoiceData')}>
            <Field label="Invoice number">{number}</Field>
            <Field label="Document type">
                {typeCode && (documentTypes[typeCode] ?? `Code ${typeCode}`)}
            </Field>
            <Field label="Issue date">{issueDate}</Field>
            <Field label="Seller">{partyDetails(summary.seller)}</Field>
            <Field label="Buyer">{partyDetails(summary.buyer)}</Field>
            <Field label="Currency">{currency}</Field>
            <Field label="Total without VAT">
                {amount(totals.taxExclusive)}
            </Field>
            {totals.taxTotal && (
                <Field label="VAT">{amount(totals.taxTotal)}</Field>
            )}
            <Field label="Total with VAT">{amount(totals.taxInclusive)}</Field>
            {totals.prepaid && (
                <Field label="Paid in advance">{amount(totals.prepaid)}</Field>
            )}
            <Field label="Amount due">{amount(totals.payableAmount)}</Field>
            <Field label="Profile">{profile}</Field>
        </dl>
    )
}

/** Shows the invoice data that a Factur-X or ZUGFeRD file contains. */
export const ViewerInvoice = memo(function ViewerInvoice({
    part,
    document,
    onError,
}: ViewerInvoiceProps): ReactElement {
    const { state, handler } = useViewerInvoice(document, onError)
    const { invoice } = state
    return (
        <>
            <div
                role="region"
                aria-label="Invoice data"
                tabIndex={0}
                style={thumbnailScroll}
            >
                {invoice.status === 'ready' ? (
                    <Summary part={part} summary={invoice.summary} />
                ) : (
                    <p role="status" {...part('sidebarMessage')}>
                        {messages[invoice.status]}
                    </p>
                )}
            </div>
            {invoice.file && (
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
