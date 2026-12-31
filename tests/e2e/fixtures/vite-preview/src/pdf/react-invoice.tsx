// A document of React components with hooks, which the page renders itself. Its
// context is also one of the page (`src/built-in/App.tsx`).
import {
    Document,
    Image,
    Page,
    PageNumber,
    Table,
    Text,
    TotalPages,
} from '@rentnerkev/pdf/react'
import { createContext, use, useContext, useMemo } from 'react'
import type { Draft } from './invoice.tsx'

/** Who shows the amounts: the page and the document have own values. */
export const Currency = createContext('none')

const loaded = new Map<string, Promise<string>>()

/** The same promise for a name, as `use()` needs it. */
function loadCustomer(name: string): Promise<string> {
    const found = loaded.get(name)
    if (found !== undefined) return found
    const promise = new Promise<string>((resolve) =>
        setTimeout(() => resolve(name), 10),
    )
    loaded.set(name, promise)
    return promise
}

function Customer({ name }: { name: string }) {
    return (
        <Text id="customer" className="mb-4 font-bold">
            {use(loadCustomer(name))}
        </Text>
    )
}

function Total({ cents }: { cents: number }) {
    return (
        <Text className="mt-4 text-right font-bold">
            Total: {(cents / 100).toFixed(2)} {useContext(Currency)}
        </Text>
    )
}

export function ReactInvoice({ number, customer, items }: Draft) {
    const rows = useMemo(
        () =>
            Array.from({ length: items }, (_, index) => ({
                position: index + 1,
                description: `Service ${index + 1}`,
                cents: (index + 1) * 1250,
            })),
        [items],
    )
    const total = rows.reduce((sum, row) => sum + row.cents, 0)
    return (
        <Currency value="EUR">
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
                    <Text role="h1" className="mb-2 text-2xl font-bold">
                        Invoice {number}
                    </Text>
                    <Customer name={customer} />
                    <Table
                        data={rows}
                        columns={[
                            { key: 'position', header: 'Pos.', width: '14mm' },
                            {
                                key: 'description',
                                header: 'Description',
                                width: '1fr',
                            },
                            {
                                key: 'cents',
                                header: 'Amount',
                                width: '30mm',
                                align: 'right',
                                format: { minorUnits: 2 },
                            },
                        ]}
                    />
                    <Total cents={total} />
                </Page>
            </Document>
        </Currency>
    )
}

/** The engine in the worker rejects it: the image is no image. */
export function BrokenReactInvoice() {
    return (
        <Document title="Broken">
            <Page>
                <Image src={new Uint8Array([0, 1, 2, 3])} alt="Not an image" />
            </Page>
        </Document>
    )
}
