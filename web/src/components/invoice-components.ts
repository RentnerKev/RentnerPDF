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
import type { InvoiceTotals as ComputedInvoiceTotals } from '../invoice/Types/invoice.types.ts'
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
import { jsx } from '../jsx-runtime.ts'
import { isRendering, useContext } from '../jsx/context.ts'
import type { PdfElement } from '../jsx/Types/element.types.ts'
import { QrCode, Table, Text, View } from './components.ts'
import { InvoiceContext } from './invoice-context.ts'
import type { ComponentName } from './Types/unknown-properties.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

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
    name: ComponentName,
    props: InvoiceComponentProps,
    lines: readonly string[],
): PdfElement | null {
    return lines.length === 0
        ? null
        : jsx(View, {
              ...forwardUnknown(name, props),
              className: props.className,
              children: lines.map((children) => jsx(Text, { children })),
          })
}

/**
 * Shows the type and number of the invoice as a heading, for example "Credit
 * note CN-42". @experimental
 */
export function InvoiceTitle(props: InvoiceComponentProps): PdfElement | null {
    const children = titleText(useInvoiceContext('InvoiceTitle'))
    return children === undefined
        ? null
        : jsx(Text, {
              ...forwardUnknown('InvoiceTitle', props),
              role: 'h1',
              className: props.className,
              children,
          })
}

/** Shows the seller, the buyer or the delivery address. @experimental */
export function InvoiceParty(props: InvoicePartyProps): PdfElement | null {
    return textGroup(
        'InvoiceParty',
        props,
        partyLines(useInvoiceContext('InvoiceParty'), props),
    )
}

/**
 * Shows the preceding invoices, the numbers of the order, contract, project
 * and despatch advice and the invoicing period, as far as the invoice has
 * them. The buyer reference is part of `InvoiceParty`. @experimental
 */
export function InvoiceReferences(
    props: InvoiceComponentProps,
): PdfElement | null {
    return textGroup(
        'InvoiceReferences',
        props,
        referenceLines(useInvoiceContext('InvoiceReferences')),
    )
}

/** Shows the invoice lines in a table with repeating headers. @experimental */
export function InvoiceLines(props: InvoiceTableProps): PdfElement {
    return jsx(Table<InvoiceLineRow>, {
        ...forwardUnknown('InvoiceLines', props),
        ...lineTable(useInvoiceContext('InvoiceLines'), props),
    })
}

/** The computed totals of an invoice. @experimental */
export type InvoiceTotals = ComputedInvoiceTotals

/** Shows document totals and VAT breakdown from the computed invoice. @experimental */
export function InvoiceTotals(props: InvoiceTotalsProps): PdfElement {
    return jsx(Table<InvoiceTotalRow>, {
        ...forwardUnknown('InvoiceTotals', props),
        ...totalsTable(useInvoiceContext('InvoiceTotals'), props),
    })
}

/**
 * Shows the payment terms, the due date and the details of the credit transfer
 * or direct debit. @experimental
 */
export function InvoicePaymentTerms(
    props: InvoicePaymentTermsProps,
): PdfElement | null {
    return textGroup(
        'InvoicePaymentTerms',
        props,
        paymentLines(useInvoiceContext('InvoicePaymentTerms'), props),
    )
}

/**
 * Shows the QR code with which a banking app fills in the transfer (EPC069-12,
 * "GiroCode" in Germany). An invoice that nobody pays with a SEPA transfer in
 * euros has none: a credit note, a direct debit, another currency or nothing
 * to pay. An account outside of the EEA needs the BIC as well. @experimental
 */
export function InvoicePaymentCode(
    props: InvoiceComponentProps,
): PdfElement | null {
    const code = paymentCode(useInvoiceContext('InvoicePaymentCode'))
    return code === undefined
        ? null
        : jsx(QrCode, {
              ...forwardUnknown('InvoicePaymentCode', props),
              className: props.className,
              ...code,
          })
}

/** Shows invoice notes, including those implied by the tax data. @experimental */
export function InvoiceNotes(props: InvoiceComponentProps): PdfElement | null {
    return textGroup(
        'InvoiceNotes',
        props,
        noteLines(useInvoiceContext('InvoiceNotes')),
    )
}

/** Shows a computed amount in the invoice currency. @experimental */
export function InvoiceAmount(props: InvoiceAmountProps): PdfElement {
    return jsx(Text, {
        ...forwardUnknown('InvoiceAmount', props),
        className: props.className,
        children: amountText(useInvoiceContext('InvoiceAmount'), props),
    })
}

/** Shows an invoice date using the document's language. @experimental */
export function InvoiceDate(props: InvoiceDateProps): PdfElement | null {
    const children = dateText(useInvoiceContext('InvoiceDate'), props)
    return children === undefined
        ? null
        : jsx(Text, {
              ...forwardUnknown('InvoiceDate', props),
              className: props.className,
              children,
          })
}
