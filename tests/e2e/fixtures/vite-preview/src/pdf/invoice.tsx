/** @jsxImportSource @rentnerkev/pdf */
// The documents of the fixture, written with the own JSX runtime and
// evaluated on the page: function components, an async component that
// loads data, context, a data table and page placeholders.
import {
    createContext,
    Document,
    Image,
    Page,
    PageNumber,
    Table,
    type TableColumn,
    Text,
    TotalPages,
    useContext,
    View,
} from '@rentnerkev/pdf'

export interface Draft {
    readonly number: string
    readonly customer: string
    /** Rows of the item table; enough rows make several pages. */
    readonly items: number
    /** How long the customer component waits for its data. */
    readonly loadMs: number
    /** A colored mark for distinguishing revisions in browser captures. */
    readonly marker?: string
}

interface Item {
    readonly position: number
    readonly description: string
    readonly cents: number
}

const Currency = createContext('EUR')

const columns = [
    { key: 'position', header: 'Pos.', width: '14mm' },
    { key: 'description', header: 'Description', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: '30mm',
        align: 'right',
        format: { minorUnits: 2 },
        sum: true,
    },
] satisfies TableColumn<Item>[]

function wait(ms: number): Promise<void> {
    return new Promise((resolve) => setTimeout(resolve, ms))
}

/** Loads the customer's name like a component that fetches its data. */
async function Customer({ name, loadMs }: { name: string; loadMs: number }) {
    await wait(loadMs)
    return <Text className="mb-4 font-bold">{name}</Text>
}

function Total({ cents }: { cents: number }) {
    const currency = useContext(Currency)
    return (
        <Text className="mt-4 text-right font-bold">
            Total: {(cents / 100).toFixed(2)} {currency}
        </Text>
    )
}

export function invoiceDocument(draft: Draft) {
    const items = Array.from({ length: draft.items }, (_, index): Item => ({
        position: index + 1,
        description: `Service ${index + 1}`,
        cents: (index + 1) * 1250,
    }))
    const total = items.reduce((sum, item) => sum + item.cents, 0)
    return (
        <Currency value="EUR">
            <Document title={`Invoice ${draft.number}`} lang="en">
                <Page
                    size="A4"
                    className="p-[20mm] text-sm"
                    footer={
                        <Text className="text-right text-[8pt]">
                            Page <PageNumber /> of <TotalPages />
                        </Text>
                    }
                >
                    {draft.marker !== undefined && (
                        <View
                            className={`mb-2 h-[10mm] w-[100mm] bg-[${draft.marker}]`}
                        />
                    )}
                    <Text role="h1" className="mb-2 text-2xl font-bold">
                        Invoice {draft.number}
                    </Text>
                    <Customer name={draft.customer} loadMs={draft.loadMs} />
                    <Table data={items} columns={columns} />
                    <Total cents={total} />
                </Page>
            </Document>
        </Currency>
    )
}

/** A document with the caller's image bytes and a registered font. */
export function imageDocument(image: Uint8Array) {
    return (
        <Document title="Logo">
            <Page className="p-[20mm]">
                <Image src={image} alt="Logo" className="h-[10mm] w-[10mm]" />
                <Text className="font-bold">Logo</Text>
            </Page>
        </Document>
    )
}

/** A document the engine in the worker rejects: the image is no image. */
export function brokenDocument() {
    return (
        <Document title="Broken">
            <Page>
                <Image src={new Uint8Array([0, 1, 2, 3])} alt="Not an image" />
            </Page>
        </Document>
    )
}
