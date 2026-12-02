/** @jsxImportSource @rentnerkev/pdf */
// invoice-document.tsx: documents for the worker engine use the own JSX
// runtime (or the factories); React elements do not cross to the worker.
import { Document, Page, Text } from '@rentnerkev/pdf'

export interface Draft {
    readonly number: string
    readonly customer: string
}

export function invoiceDocument(draft: Draft) {
    return (
        <Document title={`Invoice ${draft.number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <Text role="h1" className="text-2xl font-bold">
                    Invoice {draft.number}
                </Text>
                <Text>Customer: {draft.customer}</Text>
            </Page>
        </Document>
    )
}
