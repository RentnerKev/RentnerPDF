/** @jsxImportSource @rentnerkev/pdf */
// The invoice outline as the own JSX components, evaluated on the page:
// it imports client-safe exports from the package root, so the consumer
// check verifies that the client bundle still gets no part of the engine.
import {
    Document,
    Page,
    Text,
    renderToIrSync,
    type DocumentInput,
} from '@rentnerkev/pdf'
import { cn } from '../lib/cn.ts'

/** The outline of an invoice as an IR document, built in the browser. */
export function invoiceOutline(number: string): DocumentInput {
    return renderToIrSync(
        <Document title={`Rechnung ${number}`} lang="de">
            <Page size="A4" className={cn('p-8', 'p-[20mm]')}>
                <Text role="h1" className="text-xl font-bold text-brand">
                    Rechnung {number}
                </Text>
            </Page>
        </Document>,
    )
}
