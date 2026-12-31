/** @jsxImportSource react */
// The document of the browser preview in docs/usage.md.

// #region invoice
import { Document, Page, Text } from '@rentnerkev/pdf/react'

export interface Draft {
    readonly number: string
    readonly customer: string
}

export function Invoice({ number, customer }: Draft) {
    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page size="A4" className="p-page text-sm">
                <Text role="h1" className="text-2xl font-bold">
                    Invoice {number}
                </Text>
                <Text id="customer">Customer: {customer}</Text>
            </Page>
        </Document>
    )
}
// #endregion invoice
