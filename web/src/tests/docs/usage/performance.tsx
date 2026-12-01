// Snippets of docs/usage.md: performance tips.
import { readFile } from 'node:fs/promises'
import { Document, Image, Page, Text } from '@rentnerkev/pdf'

interface Customer {
    readonly id: string
    readonly name: string
}

const customers: Customer[] = Array.from({ length: 20 }, (_, index) => ({
    id: `K-${1000 + index}`,
    name: `Customer ${index + 1}`,
}))

const logo = await readFile('logo.png')

function Statement({ customer }: { customer: Customer }) {
    return (
        <Document title={`Statement ${customer.id}`}>
            <Page size="A4" className="p-page">
                <Image src={logo} alt="Logo" className="w-24" />
                <Text>{customer.name}</Text>
            </Page>
        </Document>
    )
}

// #region batch
import { createEngine } from '@rentnerkev/pdf'

const engine = await createEngine() // once per process, not per request

// renderMany keeps the engine's threads busy and memory bounded; with
// stopOnError the first failure ends the batch, so every result rendered.
const pdfs: Uint8Array[] = []
for await (const { pdf } of engine.renderMany(
    customers.map((customer) => <Statement customer={customer} />),
    { stopOnError: true },
)) {
    pdfs.push(pdf)
}
// #endregion batch

export { pdfs }
