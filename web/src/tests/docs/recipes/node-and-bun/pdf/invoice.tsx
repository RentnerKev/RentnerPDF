// `src/pdf/invoice.tsx` of the Node.js and Bun recipe. `loadItems` below the
// region stands in for the service's data access.

// #region invoice
import {
    Document,
    Page,
    PageNumber,
    Table,
    Text,
    TotalPages,
    type TableColumn,
} from '@rentnerkev/pdf'

interface Item {
    readonly description: string
    readonly cents: number
}

const columns = [
    { key: 'description', header: 'Beschreibung', width: '1fr' },
    {
        key: 'cents',
        header: 'Betrag',
        width: '30mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Item>[]

// Components may be async and load their data.
export async function Invoice({ number }: { number: string }) {
    const items: Item[] = await loadItems(number)
    return (
        <Document title={`Rechnung ${number}`} lang="de-DE">
            <Page
                size="A4"
                className="p-[20mm] text-[10pt]"
                footer={
                    <Text className="text-right text-[8pt]">
                        Seite <PageNumber /> von <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className="mb-4 text-xl font-bold">
                    Rechnung {number}
                </Text>
                <Table
                    data={items}
                    columns={columns}
                    rowClassName="odd:bg-gray-50"
                    totals={{ label: 'Summe' }}
                />
            </Page>
        </Document>
    )
}
// #endregion invoice

/** Placeholder positions, loaded like a database query would. */
async function loadItems(number: string): Promise<Item[]> {
    await Promise.resolve()
    return [
        { description: `Wartung ${number}`, cents: 48_000 },
        { description: 'Einrichtung Arbeitsplatz', cents: 9_500 },
        { description: 'Fahrtkosten', cents: 3_500 },
    ]
}
