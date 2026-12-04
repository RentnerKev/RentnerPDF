import { createElement, useContext, type ReactElement } from 'react'
import { requireInvoice } from '../invoice/document.ts'
import {
    amountText,
    dateText,
    lineTable,
    noteLines,
    partyLines,
    paymentLines,
    totalsTable,
} from '../invoice/presentation.ts'
import type {
    InvoiceAmountProps,
    InvoiceComponentProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoicePartyProps,
    InvoicePresentation,
    InvoiceTotalRow,
} from '../invoice/Types/presentation.ts'
import { Table, Text, View } from './components.ts'
import { InvoiceContext } from './invoice-context.ts'

const REACT_COMPONENT = Symbol.for('rentnerpdf.react-component')

function invoiceComponent<Props>(
    name: string,
    render: (
        presentation: InvoicePresentation,
        props: Props,
    ) => ReactElement | null,
): (props: Props) => ReactElement | null {
    function Component(props: Props): ReactElement | null {
        return render(requireInvoice(useContext(InvoiceContext), name), props)
    }
    Object.defineProperty(Component, 'name', { value: name })
    Object.defineProperty(Component, REACT_COMPONENT, { value: name })
    return Component
}

const textGroup = (
    className: string | undefined,
    lines: readonly string[],
): ReactElement | null =>
    lines.length === 0
        ? null
        : createElement(
              View,
              { className },
              lines.map((children, key) =>
                  createElement(Text, { key, children }),
              ),
          )

/** Shows the seller or buyer and their address. @experimental */
export const InvoiceParty = /*#__PURE__*/ invoiceComponent<InvoicePartyProps>(
    'InvoiceParty',
    (presentation, props) =>
        textGroup(props.className, partyLines(presentation, props)),
)

/** Shows the invoice lines in a table with repeating headers. @experimental */
export const InvoiceLines =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoiceLines',
        (presentation, props) =>
            createElement(
                Table<InvoiceLineRow>,
                lineTable(presentation, props),
            ),
    )

/** Shows document totals and VAT breakdown from the computed invoice. @experimental */
export const InvoiceTotals =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoiceTotals',
        (presentation, props) =>
            createElement(
                Table<InvoiceTotalRow>,
                totalsTable(presentation, props),
            ),
    )

/** Shows payment terms, due date and available transfer details. @experimental */
export const InvoicePaymentTerms =
    /*#__PURE__*/ invoiceComponent<InvoiceComponentProps>(
        'InvoicePaymentTerms',
        (presentation, { className }) =>
            textGroup(className, paymentLines(presentation)),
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
