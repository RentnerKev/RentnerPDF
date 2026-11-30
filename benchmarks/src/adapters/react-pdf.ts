import {
    Document,
    Font,
    Image,
    Page,
    StyleSheet,
    Text,
    View,
    renderToBuffer,
} from '@react-pdf/renderer'
import { createElement as h, type ReactElement } from 'react'
import { pageLabel } from '../lib/invoice.ts'
import type { InvoiceView } from '../scenarios/Types/invoice-view.ts'
import type { Adapter } from './Types/adapter.ts'

type PdfDocument = Parameters<typeof renderToBuffer>[0]

interface Logo {
    readonly src: { readonly data: Buffer; readonly format: 'png' }
    readonly width: number
    readonly height: number
}

// createElement instead of JSX keeps the harness runnable by Node's type
// stripping without a build step; JSX compiles to the same calls.
const styles = StyleSheet.create({
    page: {
        fontFamily: 'Roboto',
        fontSize: 9,
        paddingTop: 42,
        paddingHorizontal: 57,
        paddingBottom: 64,
    },
    header: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 28,
    },
    supplier: { textAlign: 'right' },
    bold: { fontWeight: 'bold' },
    senderLine: { fontSize: 7, color: '#6b7280', marginBottom: 6 },
    addressRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        marginBottom: 24,
    },
    metaRow: { flexDirection: 'row', justifyContent: 'flex-end' },
    metaLabel: { width: 80, color: '#6b7280' },
    title: { fontSize: 16, fontWeight: 'bold', marginBottom: 12 },
    tableHeader: {
        flexDirection: 'row',
        borderBottomWidth: 1,
        borderBottomColor: '#111827',
        paddingVertical: 4,
        fontWeight: 'bold',
    },
    tableRow: { flexDirection: 'row', paddingVertical: 3 },
    zebra: { backgroundColor: '#f3f4f6' },
    cell: { paddingHorizontal: 3 },
    totals: { marginTop: 10, marginLeft: 'auto', width: 200 },
    totalRow: {
        flexDirection: 'row',
        justifyContent: 'space-between',
        paddingVertical: 2,
    },
    footer: {
        position: 'absolute',
        bottom: 28,
        left: 57,
        right: 57,
        flexDirection: 'row',
        justifyContent: 'space-between',
        fontSize: 7,
        color: '#6b7280',
    },
})

const cells = (view: InvoiceView, values: readonly string[]): ReactElement[] =>
    view.columns.map((column, index) =>
        h(
            Text,
            {
                key: column.header,
                style: [
                    styles.cell,
                    { flex: column.weight, textAlign: column.align },
                ],
            },
            values[index] ?? '',
        ),
    )

const invoiceDocument = (view: InvoiceView, logo: Logo): PdfDocument =>
    h(
        Document,
        { title: view.title },
        h(
            Page,
            { size: 'A4', style: styles.page },
            h(
                View,
                { style: styles.header },
                h(Image, {
                    src: logo.src,
                    style: { width: logo.width, height: logo.height },
                }),
                h(
                    View,
                    { style: styles.supplier },
                    ...view.supplierLines.map((line, index) =>
                        h(
                            Text,
                            {
                                key: line,
                                style: index === 0 ? styles.bold : {},
                            },
                            line,
                        ),
                    ),
                ),
            ),
            h(Text, { style: styles.senderLine }, view.senderLine),
            h(
                View,
                { style: styles.addressRow },
                h(
                    View,
                    null,
                    ...view.recipientLines.map((line) =>
                        h(Text, { key: line }, line),
                    ),
                ),
                h(
                    View,
                    null,
                    ...view.meta.map(([label, value]) =>
                        h(
                            View,
                            { key: label, style: styles.metaRow },
                            h(Text, { style: styles.metaLabel }, label),
                            h(Text, null, value),
                        ),
                    ),
                ),
            ),
            h(Text, { style: styles.title }, view.title),
            h(
                View,
                { style: styles.tableHeader },
                ...cells(
                    view,
                    view.columns.map((column) => column.header),
                ),
            ),
            ...view.rows.map((row, index) =>
                h(
                    View,
                    {
                        key: row[0],
                        style:
                            index % 2 === 1
                                ? [styles.tableRow, styles.zebra]
                                : styles.tableRow,
                        wrap: false,
                    },
                    ...cells(view, row),
                ),
            ),
            h(
                View,
                { style: styles.totals },
                ...view.totals.map(([label, value], index) =>
                    h(
                        View,
                        {
                            key: label,
                            style:
                                index === view.totals.length - 1
                                    ? [styles.totalRow, styles.bold]
                                    : styles.totalRow,
                        },
                        h(Text, null, label),
                        h(Text, null, value),
                    ),
                ),
            ),
            h(
                View,
                { style: styles.footer, fixed: true },
                h(Text, null, view.footerLine),
                h(Text, {
                    render: ({ pageNumber, totalPages }) =>
                        pageLabel(pageNumber, totalPages),
                }),
            ),
        ),
    )

const helloDocument = (text: string): PdfDocument =>
    h(
        Document,
        { title: 'Hello world' },
        h(
            Page,
            { size: 'A4', style: styles.page },
            h(Text, { style: { fontSize: 12 } }, text),
        ),
    )

export const reactPdfAdapter: Adapter = {
    setup: async (assets) => {
        Font.register({
            family: 'Roboto',
            fonts: [
                { src: assets.fonts.regular.path, fontWeight: 'normal' },
                { src: assets.fonts.bold.path, fontWeight: 'bold' },
            ],
        })
        const logo: Logo = {
            src: { data: Buffer.from(assets.logo.png), format: 'png' },
            width: assets.logo.widthPt,
            height: assets.logo.heightPt,
        }
        return {
            render: async (scenario) =>
                renderToBuffer(
                    scenario.kind === 'hello'
                        ? helloDocument(scenario.text)
                        : invoiceDocument(scenario.view, logo),
                ),
        }
    },
}
