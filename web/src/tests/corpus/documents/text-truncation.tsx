// Text that ends with an ellipsis: product names in narrow columns of an
// element table and a data table, a name of two lines, an address with a line
// limit, a delivery note whose bold run and link are cut, a right-aligned
// label and a Hebrew line, whose ellipsis is on the left.
import {
    Cell,
    Document,
    Link,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const screw = 'Stainless steel hexagon head screw with washer, M8 × 40 mm'
const anchor = 'Heavy-duty anchor for cracked and uncracked concrete, M12'

const stock = [
    { item: screw, location: 'Aisle 4, shelf 12' },
    { item: 'Hex nut M8', location: 'Aisle 4' },
    { item: anchor, location: 'Outdoor storage, gate 2' },
]

export function TextTruncation(): PdfElement {
    return (
        <Document
            title="Order overview"
            author="Muster GmbH"
            creator="RentnerPDF corpus"
            creationDate="2026-12-01T09:00:00+01:00"
            lang="en"
            tagged
        >
            <Page
                size={{ width: 298, height: 420 }}
                className="p-[10mm] text-[9pt] leading-snug"
            >
                <Text role="h1" className="truncate text-base font-bold">
                    Order overview for the construction site in Musterstadt
                </Text>
                <View className="mt-2 flex flex-row justify-between gap-4">
                    <Text className="line-clamp-3 w-[36mm]">
                        {
                            'Muster GmbH & Co. KG\nMusterstraße 1, rear building\n12345 Musterstadt'
                        }
                    </Text>
                    <Text className="w-[30mm] truncate text-right text-slate-500">
                        Customer reference 2026-12-0042
                    </Text>
                </View>
                <Table
                    className="mt-2"
                    columns={[
                        { width: '14mm' },
                        { width: '38mm' },
                        { width: '1fr', align: 'right' },
                    ]}
                    cellClassName="px-1 py-0.5"
                >
                    <Row header className="border-b font-bold">
                        <Cell>No.</Cell>
                        <Cell>Product</Cell>
                        <Cell>Price</Cell>
                    </Row>
                    <Row className="border-b border-slate-300">
                        <Cell>4711</Cell>
                        <Cell className="truncate">{screw}</Cell>
                        <Cell>12.90 €</Cell>
                    </Row>
                    <Row className="border-b border-slate-300">
                        <Cell>4712</Cell>
                        <Cell className="line-clamp-2">{anchor}</Cell>
                        <Cell>48.00 €</Cell>
                    </Row>
                    <Row className="border-b border-slate-300">
                        <Cell>4713</Cell>
                        <Cell className="truncate">Hex nut M8</Cell>
                        <Cell>3.50 €</Cell>
                    </Row>
                </Table>
                <Table
                    className="mt-3 text-[8pt]"
                    data={stock}
                    columns={[
                        { key: 'item', header: 'Item in stock', width: '1fr' },
                        {
                            key: 'location',
                            header: 'Storage location',
                            width: '18mm',
                        },
                    ]}
                    headerClassName="bg-slate-100 font-bold"
                    cellClassName="truncate px-1 py-0.5"
                />
                <Text className="mt-3 line-clamp-2 w-[60mm]">
                    Please <Text className="font-bold">check the delivery</Text>{' '}
                    and read the{' '}
                    <Link
                        src="https://example.com/returns"
                        className="text-blue-700 underline"
                    >
                        return policy for damaged or incomplete deliveries
                    </Link>{' '}
                    before you sign.
                </Text>
                <View className="mt-2 w-[40mm] truncate border-l border-slate-300 pl-2">
                    <Text dir="rtl" lang="he">
                        הזמנה עבור אתר הבנייה בעיר הגדולה ליד הים
                    </Text>
                </View>
            </Page>
        </Document>
    )
}
