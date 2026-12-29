// A route of docs/usage.md that renders with the options of `pdf.config.ts`.
import { Document, Page, Text } from '@rentnerkev/pdf'

function Invoice({ number }: { number: string }) {
    return (
        <Document title={`Invoice ${number}`}>
            <Page size="A4" className="p-page">
                <Text className="text-brand">Invoice {number}</Text>
            </Page>
        </Document>
    )
}

// #region route
import './pdf.config.ts'
import { pdfResponse } from '@rentnerkev/pdf'

export function GET(request: Request): Promise<Response> {
    return pdfResponse(request, <Invoice number="RE-1001" />)
}
// #endregion route
