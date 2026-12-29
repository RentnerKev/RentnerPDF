import {
    cloneElement,
    createElement,
    useContext,
    type ReactElement,
} from 'react'
import { markReactComponent } from '../components/react-component.ts'
import type { ComponentName } from '../components/Types/unknown-properties.types.ts'
import { forwardUnknown } from '../components/unknown-properties.ts'
import { requireInvoice } from '../invoice/document.ts'
import { paymentCode } from '../invoice/payment-code.ts'
import {
    amountText,
    dateText,
    lineTable,
    noteLines,
    partyLines,
    paymentLines,
    referenceLines,
    titleText,
    totalsTable,
} from '../invoice/presentation.ts'
import type {
    InvoiceAmountProps,
    InvoiceComponentProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoicePartyProps,
    InvoicePaymentTermsProps,
    InvoicePresentation,
    InvoiceTableProps,
    InvoiceTotalRow,
    InvoiceTotalsProps,
} from '../invoice/Types/presentation.types.ts'
import { QrCode, Table, Text, View } from './components.ts'
import { InvoiceContext } from './invoice-context.ts'

function invoiceComponent<Props extends object>(
    name: ComponentName,
    render: (
        presentation: InvoicePresentation,
        props: Props,
    ) => ReactElement | null,
): (props: Props) => ReactElement | null {
    function Component(props: Props): ReactElement | null {
        const element = render(
            requireInvoice(useContext(InvoiceContext), name),
            props,
        )
        const unknown = forwardUnknown(name, props)
        return element && unknown ? cloneElement(element, unknown) : element
    }
    return markReactComponent(Component, name)
}

function textGroup(
    className: string | undefined,
    lines: readonly string[],
): ReactElement | null {
    return lines.length === 0
        ? null
        : createElement(
              View,
              { className },
              lines.map((children, key) =>
                  createElement(Text, { key, children }),
              ),
          )
}

/**
 * Shows the type and number of the invoice as a heading, for example "Credit
 * note CN-42". @experimental
 */
export const InvoiceTitle =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoiceTitle',
        (presentation, { className }) => {
            const children = titleText(presentation)
            return children === undefined
                ? null
                : createElement(Text, { role: 'h1', className, children })
        },
    )

/** Shows the seller, the buyer or the delivery address. @experimental */
export const InvoiceParty = /*#__PURE__*/ invoiceComponent<InvoicePartyProps>(
    'InvoiceParty',
    (presentation, props) =>
        textGroup(props.className, partyLines(presentation, props)),
)

/**
 * Shows the preceding invoices, the numbers of the order, contract, project
 * and despatch advice and the invoicing period, as far as the invoice has
 * them. The buyer reference is part of `InvoiceParty`. @experimental
 */
export const InvoiceReferences =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoiceReferences',
        (presentation, { className }) =>
            textGroup(className, referenceLines(presentation)),
    )

/** Shows the invoice lines in a table with repeating headers. @experimental */
export const InvoiceLines = /*#__PURE__*/ invoiceComponent<InvoiceTableProps>(
    'InvoiceLines',
    (presentation, props) =>
        createElement(Table<InvoiceLineRow>, lineTable(presentation, props)),
)

/** Shows document totals and VAT breakdown from the computed invoice. @experimental */
export const InvoiceTotals = /*#__PURE__*/ invoiceComponent<InvoiceTotalsProps>(
    'InvoiceTotals',
    (presentation, props) =>
        createElement(Table<InvoiceTotalRow>, totalsTable(presentation, props)),
)

/**
 * Shows the payment terms, the due date and the details of the credit transfer
 * or direct debit. @experimental
 */
export const InvoicePaymentTerms =
    /*#__PURE__*/ invoiceComponent<InvoicePaymentTermsProps>(
        'InvoicePaymentTerms',
        (presentation, props) =>
            textGroup(props.className, paymentLines(presentation, props)),
    )

/**
 * Shows the QR code with which a banking app fills in the transfer (EPC069-12,
 * "GiroCode" in Germany). An invoice that nobody pays with a SEPA transfer in
 * euros has none: a credit note, a direct debit, another currency or nothing
 * to pay. An account outside of the EEA needs the BIC as well. @experimental
 */
export const InvoicePaymentCode =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoicePaymentCode',
        (presentation, { className }) => {
            const code = paymentCode(presentation)
            return code === undefined
                ? null
                : createElement(QrCode, { className, ...code })
        },
    )

/** Shows invoice notes, including those implied by the tax data. @experimental */
export const InvoiceNotes =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoiceNotes',
        (presentation, { className }) =>
            textGroup(className, noteLines(presentation)),
    )

/** Shows a computed amount in the invoice currency. @experimental */
export const InvoiceAmount = /*#__PURE__*/ invoiceComponent<InvoiceAmountProps>(
    'InvoiceAmount',
    (presentation, props) =>
        createElement(Text, {
            className: props.className,
            children: amountText(presentation, props),
        }),
)

/** Shows an invoice date using the document's language. @experimental */
export const InvoiceDate = /*#__PURE__*/ invoiceComponent<InvoiceDateProps>(
    'InvoiceDate',
    (presentation, props) => {
        const children = dateText(presentation, props)
        return children === undefined
            ? null
            : createElement(Text, { className: props.className, children })
    },
)
