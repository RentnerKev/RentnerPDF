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
import type { InvoiceTotals as ComputedInvoiceTotals } from '../invoice/Types/invoice.types.ts'
import type {
    InvoiceAmountProps,
    InvoiceComponentProps,
    InvoiceDateProps,
    InvoiceLineRow,
    InvoicePartyProps,
    InvoicePresentation,
    InvoiceTableProps,
    InvoiceTotalRow,
    InvoiceTotalsProps,
} from '../invoice/Types/presentation.types.ts'
import { jsx } from '../jsx-runtime.ts'
import { isRendering, useContext } from '../jsx/context.ts'
import type { PdfElement } from '../jsx/Types/element.types.ts'
import { Table, Text, View } from './components.ts'
import { InvoiceContext } from './invoice-context.ts'

function useInvoiceContext(name: string): InvoicePresentation {
    // React (renderToPdf) calls these functions without the own runtime.
    if (!isRendering()) {
        throw new TypeError(
            `<${name}> from @rentnerkev/pdf renders only as an element of the own JSX runtime (in JSX or with jsx(), not by calling it); with renderToPdf(), import the components from @rentnerkev/pdf/react.`,
        )
    }
    return requireInvoice(useContext(InvoiceContext), name)
}

function textGroup(
    className: string | undefined,
    lines: readonly string[],
): PdfElement | null {
    return lines.length === 0
        ? null
        : jsx(View, {
              className,
              children: lines.map((children) => jsx(Text, { children })),
          })
}

/** Shows the seller or buyer and their address. @experimental */
export function InvoiceParty(props: InvoicePartyProps): PdfElement | null {
    return textGroup(
        props.className,
        partyLines(useInvoiceContext('InvoiceParty'), props),
    )
}

/** Shows the invoice lines in a table with repeating headers. @experimental */
export function InvoiceLines(props: InvoiceTableProps): PdfElement {
    return jsx(
        Table<InvoiceLineRow>,
        lineTable(useInvoiceContext('InvoiceLines'), props),
    )
}

/** The computed totals of an invoice. @experimental */
export type InvoiceTotals = ComputedInvoiceTotals

/** Shows document totals and VAT breakdown from the computed invoice. @experimental */
export function InvoiceTotals(props: InvoiceTotalsProps): PdfElement {
    return jsx(
        Table<InvoiceTotalRow>,
        totalsTable(useInvoiceContext('InvoiceTotals'), props),
    )
}

/** Shows payment terms, due date and available transfer details. @experimental */
export function InvoicePaymentTerms(
    props: InvoiceComponentProps,
): PdfElement | null {
    return textGroup(
        props.className,
        paymentLines(useInvoiceContext('InvoicePaymentTerms')),
    )
}

/** Shows invoice notes, including those implied by the tax data. @experimental */
export function InvoiceNotes(props: InvoiceComponentProps): PdfElement | null {
    return textGroup(
        props.className,
        noteLines(useInvoiceContext('InvoiceNotes')),
    )
}

/** Shows a computed amount in the invoice currency. @experimental */
export function InvoiceAmount(props: InvoiceAmountProps): PdfElement {
    return jsx(Text, {
        className: props.className,
        children: amountText(useInvoiceContext('InvoiceAmount'), props),
    })
}

/** Shows an invoice date using the document's language. @experimental */
export function InvoiceDate(props: InvoiceDateProps): PdfElement | null {
    const children = dateText(useInvoiceContext('InvoiceDate'), props)
    return children === undefined
        ? null
        : jsx(Text, { className: props.className, children })
}
