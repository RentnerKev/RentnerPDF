// The ZUGFeRD recipe and Standards workflow render this sample on stationery.

// #region invoice
import { readFile, writeFile } from 'node:fs/promises'
import {
    createEngine,
    createInvoice,
    Document,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTotals,
    Page,
    Text,
    View,
} from '@rentnerkev/pdf'

const stationery = await readFile('letterhead.pdf')
const vat = { category: 'S', rate: '19' } as const

const invoice = createInvoice({
    number: 'RE-2026-0042',
    issueDate: '2026-12-01',
    dueDate: '2026-12-15',
    deliveryDate: '2026-11-30',
    currency: 'EUR',
    seller: {
        name: 'Muster IT GmbH',
        address: {
            line1: 'Musterstraße 1',
            postalCode: '12345',
            city: 'Musterstadt',
            countryCode: 'DE',
        },
        vatId: 'DE123456789',
    },
    buyer: {
        name: 'Beispiel AG',
        address: {
            line1: 'Beispielweg 2',
            postalCode: '54321',
            city: 'Beispielstadt',
            countryCode: 'DE',
        },
    },
    buyerReference: 'PO-2026-118',
    lines: [
        {
            name: 'IT-Wartungsvertrag Dezember 2026',
            quantity: '1',
            unitCode: 'C62',
            unitPrice: '450.00',
            tax: vat,
        },
        {
            name: 'Einrichtung Firewall',
            quantity: '3',
            unitCode: 'HUR',
            unitPrice: '85.00',
            tax: vat,
        },
    ],
    payment: { iban: 'DE02120300000000202051' },
    paymentTerms: 'Zahlbar ohne Abzug.',
})

const document = (
    <Document
        title={`Rechnung ${invoice.number}`}
        lang="de-DE"
        creationDate="2026-12-01T09:30:00+01:00"
        eInvoice={{ invoice, profile: 'EN 16931' }}
    >
        <Page
            size="A4"
            letterhead={{ src: stationery }}
            className="px-[20mm] pt-[35mm] pb-[25mm] text-[10pt]"
        >
            <InvoiceParty party="seller" className="mb-2" />
            <InvoiceParty party="buyer" />
            <Text role="h1" className="mt-4 text-lg font-bold">
                Rechnung {invoice.number}
            </Text>
            <View className="flex flex-row gap-2">
                <Text>Rechnungsdatum</Text>
                <InvoiceDate />
            </View>
            <View className="flex flex-row gap-2">
                <Text>Leistungsdatum</Text>
                <InvoiceDate field="deliveryDate" />
            </View>
            <Text className="mb-4">Ihre Referenz {invoice.buyerReference}</Text>
            <InvoiceLines />
            <InvoiceTotals className="mt-2 ml-auto w-[80mm]" />
            <InvoicePaymentTerms className="mt-4" />
            <InvoiceNotes />
        </Page>
    </Document>
)

using engine = await createEngine()
const result = await engine.renderDetailed(document)
await writeFile('RE-2026-0042.pdf', result.pdf)
// #endregion invoice

export { result }
