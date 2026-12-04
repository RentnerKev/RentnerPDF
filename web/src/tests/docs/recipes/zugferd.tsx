// Snippets of docs/recipes/zugferd.md: a ZUGFeRD / Factur-X invoice as
// PDF/A-3b on the company's stationery with the caller's EN 16931 XML
// attached. The snippet test and `bun scripts/validate-pdf.ts` (Mustang in
// CI) run this file in a directory that holds factur-x.xml
// (fixtures/zugferd/factur-x.xml) and letterhead.pdf
// (fixtures/pdf/letterhead.pdf).

// #region invoice
import { readFile, writeFile } from 'node:fs/promises'
import {
    createEngine,
    Document,
    Page,
    Table,
    Text,
    View,
    type TableColumn,
} from '@rentnerkev/pdf'

// The invoice XML from your billing system. RentnerPDF does not create or
// check it; it embeds the bytes as they are.
const xml = await readFile('factur-x.xml')
// The company's stationery, exported from any program with its fonts
// embedded. PDF/A draws it again with the engine's own operations.
const stationery = await readFile('letterhead.pdf')

interface Item {
    readonly description: string
    readonly quantity: string
    readonly cents: number
}

// The same lines and amounts as the XML.
const items: Item[] = [
    {
        description: 'IT-Wartungsvertrag Dezember 2026',
        quantity: '1',
        cents: 45000,
    },
    {
        description: 'Einrichtung Firewall, Stunden',
        quantity: '3 × 85,00 €',
        cents: 25500,
    },
]

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }
const columns = [
    { key: 'description', header: 'Leistung', width: '1fr' },
    { key: 'quantity', header: 'Menge', width: '32mm', align: 'right' },
    {
        key: 'cents',
        header: 'Netto',
        width: '30mm',
        align: 'right',
        sum: true,
        format: euro,
    },
] satisfies TableColumn<Item>[]

const invoice = (
    <Document
        title="Rechnung RE-2026-0042"
        author="Muster IT GmbH"
        lang="de-DE"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'factur-x.xml',
                src: xml,
                mimeType: 'text/xml',
                description: 'Factur-X/ZUGFeRD invoice, profile EN 16931',
                relationship: 'Alternative',
                modificationDate: '2026-12-01T09:30:00+01:00',
            },
        ]}
        facturX={{ conformanceLevel: 'EN 16931' }}
    >
        <Page
            size="A4"
            letterhead={{ src: stationery }}
            className="px-[20mm] pt-[45mm] pb-[25mm] text-[10pt]"
        >
            <Text className="text-[8pt] text-gray-600">
                Muster IT GmbH · Musterstraße 1 · 12345 Musterstadt
            </Text>
            <Text className="mt-2">
                {'Beispiel AG\nBeispielweg 2\n54321 Beispielstadt'}
            </Text>
            <Text role="h1" className="mt-10 text-lg font-bold">
                Rechnung RE-2026-0042
            </Text>
            <Text className="mb-4">
                Rechnungsdatum 01.12.2026 · Leistungsdatum 30.11.2026 · Ihre
                Bestellung PO-2026-118
            </Text>
            <Table
                data={items}
                columns={columns}
                totals={{ label: 'Summe netto' }}
            />
            <View className="mt-2 ml-auto w-[80mm]">
                <View className="flex justify-between">
                    <Text>Umsatzsteuer 19 %</Text>
                    <Text>133,95 €</Text>
                </View>
                <View className="flex justify-between font-bold">
                    <Text>Rechnungsbetrag</Text>
                    <Text>838,95 €</Text>
                </View>
            </View>
            <Text className="mt-8">
                Zahlbar bis 15.12.2026 ohne Abzug auf IBAN DE02 1203 0000 0000
                2020 51.
            </Text>
            <Text className="mt-2 text-[8pt] text-gray-600">
                USt-IdNr. DE123456789
            </Text>
        </Page>
    </Document>
)

const engine = await createEngine()
await writeFile('RE-2026-0042.pdf', await engine.render(invoice))
// #endregion invoice

const result = await (await createEngine()).renderDetailed(invoice)

export { result }
