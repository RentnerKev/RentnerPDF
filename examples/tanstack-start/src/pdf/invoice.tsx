import {
    Cell,
    Document,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'
import type { InvoiceDraft } from './invoice-draft.ts'

const euro = { minorUnits: 2, decimal: '.', group: ',', prefix: '€' }

/**
 * The document of the preview and of the PDF. Its ids are the names of the
 * form fields, so a click on the page finds the field behind it.
 */
export function Invoice({ number, customer, items }: InvoiceDraft) {
    const amounts = items.map((item) => item.quantity * item.unitCents)
    const total = amounts.reduce((sum, amount) => sum + amount, 0)

    return (
        <Document title={`Invoice ${number}`} lang="en">
            <Page
                size="A4"
                className="p-[20mm] text-sm"
                footer={
                    <Text className="text-right text-[8pt]">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <Text id="number" role="h1" className="mb-2 text-2xl font-bold">
                    Invoice {number}
                </Text>
                <Text id="customer" className="mb-8">
                    {customer}
                </Text>
                <Table
                    columns={[
                        { width: '1fr' },
                        { width: '20mm', align: 'right' },
                        { width: '35mm', align: 'right', format: euro },
                    ]}
                    cellClassName="px-2 py-1"
                >
                    <Row header className="border-b font-bold">
                        <Cell>Description</Cell>
                        <Cell>Quantity</Cell>
                        <Cell>Amount</Cell>
                    </Row>
                    {items.map((item, index) => (
                        // Two items can be the same.
                        <Row key={index} className="odd:bg-gray-50">
                            <Cell>
                                <Text id={`description-${index}`}>
                                    {item.description}
                                </Text>
                            </Cell>
                            <Cell>{item.quantity}</Cell>
                            <Cell value={amounts[index]} />
                        </Row>
                    ))}
                    <Row footer className="border-t font-bold">
                        <Cell colSpan={2}>Total</Cell>
                        <Cell value={total} />
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}
