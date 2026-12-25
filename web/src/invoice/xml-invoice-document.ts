// The PDF view of an invoice XML: the invoice components with the rows of
// the XML, generic sections for what they do not show, and the marking of
// the original file on the first page and in the footer of every page. The
// document embeds no invoice XML and writes no Factur-X metadata.
import {
    Document,
    Page,
    PageNumber,
    Text,
    TotalPages,
    View,
} from '../components/components.ts'
import {
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTotals,
} from '../components/invoice-components.ts'
import { InvoiceContext } from '../components/invoice-context.ts'
import { jsx } from '../jsx-runtime.ts'
import type { PdfElement } from '../jsx/Types/element.types.ts'
import { invoiceLabels, type InvoiceLabels } from './labels.ts'
import type { InvoiceRowsPresentation } from './Types/presentation.types.ts'
import type { XmlInvoice } from './Types/xml-invoice.types.ts'
import type {
    XmlInvoiceField,
    XmlInvoiceFieldGroup,
    XmlInvoiceSource,
} from './Types/xml-invoice-view.types.ts'
import { xmlInvoiceDetails } from './xml-invoice-details.ts'
import { xmlInvoiceRows } from './xml-invoice-rows.ts'
import { codeName, joined, xmlInvoiceText } from './xml-invoice-text.ts'

const creditNoteTypes: ReadonlySet<string> = new Set(['261', '381', '396'])

/** The title: the name of the document type and the invoice number. */
function titleOf(invoice: XmlInvoice, labels: InvoiceLabels): string {
    const typeCode = invoice.typeCode?.value ?? ''
    const fallback =
        invoice.syntax === 'ubl-credit-note' || creditNoteTypes.has(typeCode)
            ? labels.creditNote
            : labels.invoice
    const name = codeName(labels.documentTypes, typeCode) ?? fallback
    return joined(' ', name, invoice.number?.value || undefined) ?? name
}

function heading(role: 'h2' | 'h3', children: string): PdfElement {
    return jsx(Text, {
        role,
        className:
            role === 'h2'
                ? 'mt-5 mb-1 text-[11pt] font-bold'
                : 'mt-2 mb-0.5 font-bold',
        children,
    })
}

/** A label and its values, each value a line of its own. */
function fieldRow({ label, values }: XmlInvoiceField): PdfElement {
    return jsx(View, {
        className: 'flex flex-row gap-3',
        children: [
            jsx(Text, {
                className: 'w-[48mm] shrink-0 text-gray-600',
                children: label,
            }),
            jsx(View, {
                className: 'flex-1',
                children: values.map((value) => jsx(Text, { children: value })),
            }),
        ],
    })
}

function fieldGroups(groups: readonly XmlInvoiceFieldGroup[]): PdfElement[] {
    return groups.flatMap(({ title, fields }) => [
        heading('h3', title),
        ...fields.map(fieldRow),
    ])
}

/** Labels the original file on the first page: its name and SHA-256 hash. */
function notice(labels: InvoiceLabels, source: XmlInvoiceSource) {
    return jsx(View, {
        className: 'mb-4 rounded border border-gray-400 bg-gray-100 p-2',
        children: [
            jsx(Text, { className: 'mb-1', children: labels.viewNotice }),
            fieldRow({ label: labels.originalFile, values: [source.fileName] }),
            fieldRow({ label: labels.sha256, values: [source.sha256] }),
        ],
    })
}

/**
 * The document that `renderXmlInvoice()` renders: `invoice` with the labels,
 * numbers and dates of `locale`, marked as a view of the file `source`.
 */
export function xmlInvoiceDocument(
    invoice: XmlInvoice,
    source: XmlInvoiceSource,
    locale: string,
): PdfElement {
    const labels = invoiceLabels(locale)
    const text = xmlInvoiceText(
        locale,
        labels,
        invoice.currency?.value || undefined,
    )
    const rows = xmlInvoiceRows(invoice, text, labels, locale)
    const details = xmlInvoiceDetails(invoice, text, labels, locale)
    const title = titleOf(invoice, labels)
    const presentation: InvoiceRowsPresentation = { rows, locale }
    const footer = jsx(Text, {
        className: 'border-t border-gray-400 pt-1 text-[7pt] text-gray-600',
        children: [
            `${labels.viewFooter} ${source.fileName} · ${labels.page} `,
            jsx(PageNumber, {}),
            ` ${labels.of} `,
            jsx(TotalPages, {}),
        ],
    })
    const content: (PdfElement | null)[] = [
        jsx(Text, {
            role: 'h1',
            className: 'mb-3 text-[16pt] font-bold',
            children: title,
        }),
        notice(labels, source),
        jsx(View, {
            className: 'flex flex-row gap-6',
            children: [
                jsx(InvoiceParty, { party: 'seller', className: 'flex-1' }),
                jsx(InvoiceParty, { party: 'buyer', className: 'flex-1' }),
            ],
        }),
        rows.dates.issueDate === undefined
            ? null
            : jsx(View, {
                  className: 'mt-3 flex flex-row gap-3',
                  children: [
                      jsx(Text, {
                          className: 'w-[48mm] shrink-0 text-gray-600',
                          children: labels.issueDate,
                      }),
                      jsx(InvoiceDate, { className: 'font-bold' }),
                  ],
              }),
        ...(details.document.length === 0
            ? []
            : [
                  heading('h2', labels.details),
                  ...fieldGroups(details.document),
              ]),
        rows.lines.length === 0 ? null : heading('h2', labels.lineItems),
        rows.lines.length === 0
            ? null
            : jsx(InvoiceLines, { cellClassName: 'px-1 py-0.5' }),
        ...(details.allowanceCharges.length === 0
            ? []
            : [
                  heading('h2', labels.allowancesCharges),
                  ...details.allowanceCharges.map(fieldRow),
              ]),
        rows.totals.length === 0
            ? null
            : jsx(InvoiceTotals, {
                  className: 'mt-4 ml-auto w-[100mm]',
                  cellClassName: 'px-1 py-0.5',
              }),
        jsx(InvoicePaymentTerms, { className: 'mt-4' }),
        jsx(InvoiceNotes, { className: 'mt-4' }),
        ...(details.parties.length === 0
            ? []
            : [
                  heading('h2', labels.furtherDetails),
                  ...fieldGroups(details.parties),
              ]),
        ...(details.lines.length === 0
            ? []
            : [
                  heading('h2', labels.lineDetails),
                  ...fieldGroups(details.lines),
              ]),
    ]
    return jsx(Document, {
        title,
        subject: `${labels.viewFooter} ${source.fileName}`,
        lang: locale,
        children: jsx(InvoiceContext, {
            value: presentation,
            children: jsx(Page, {
                size: 'A4',
                className: 'px-[18mm] pt-[15mm] pb-[12mm] text-[9pt]',
                footer,
                children: content.filter((node) => node !== null),
            }),
        }),
    })
}
