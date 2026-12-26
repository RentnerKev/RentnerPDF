// `space-*` and `divide-*`: a price list whose entries are components,
// fragments and lists, figures with lines between them, overlapping circles,
// colors and line styles, children with classes of their own, reversed and
// right-to-left rows, a grid, columns, and lists and tables that go on on the
// next page with lines between their rows and cells.
import { Cell, Document, Page, Row, Table, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const services = [
    ['Setup', 'Installation on site, with a short training', '480.00'],
    ['Maintenance', 'Every quarter, with a written report', '95.00'],
    ['Backup', 'Every night, kept for ninety days', '29.00'],
] as const

const figures = [
    ['1,284', 'Orders'],
    ['97.3 %', 'On time'],
    ['4.8', 'Rating'],
    ['12', 'Returns'],
] as const

const colors = [
    'bg-sky-600',
    'bg-teal-600',
    'bg-amber-500',
    'bg-rose-500',
    'bg-violet-600',
]

const bookings = Array.from({ length: 22 }, (_, index) => ({
    day: `${String((index % 28) + 1).padStart(2, '0')}.03.2026`,
    text: index % 6 === 4 ? 'Transfer for several invoices' : 'Card payment',
    amount: 1250 + index * 735,
}))

function Heading({ children }: { children: string }): PdfElement {
    return (
        <Text role="h2" className="mt-4 mb-1.5 font-bold keep-with-next">
            {children}
        </Text>
    )
}

function Service({ index }: { index: number }): PdfElement {
    const [name = '', text = '', price = ''] = services[index] ?? []
    return (
        <View className="flex justify-between gap-4 py-1.5">
            <View className="space-y-0.5">
                <Text className="font-bold">{name}</Text>
                <Text className="text-gray-600">{text}</Text>
            </View>
            <Text>{price}</Text>
        </View>
    )
}

function PriceList(): PdfElement {
    return (
        <View className="divide-y divide-gray-300 border-y border-gray-500">
            <Service index={0} />
            <>
                <Service index={1} />
                <Service index={2} />
            </>
            {['Travel', 'Parts'].map((name) => (
                <Text key={name} className="py-1">
                    {`${name}: as agreed`}
                </Text>
            ))}
            {null}
        </View>
    )
}

function Figures(): PdfElement {
    return (
        <View className="flex divide-x-2 divide-teal-300">
            {figures.map(([value, label]) => (
                <View key={label} className="flex-1 px-3 text-center">
                    <Text className="text-lg font-bold">{value}</Text>
                    <Text>{label}</Text>
                </View>
            ))}
        </View>
    )
}

function Circles({ classes }: { classes: string }): PdfElement {
    return (
        <View className={`flex ${classes}`}>
            {colors.map((color, index) => (
                <View
                    key={color}
                    className={`size-7 rounded-full border-2 border-white pt-1 text-center font-bold text-white ${color}`}
                >
                    <Text>{String(index + 1)}</Text>
                </View>
            ))}
        </View>
    )
}

function Boxes({ classes, dir }: { classes: string; dir?: 'rtl' }): PdfElement {
    return (
        <View dir={dir} className={`bg-sky-50 ${classes}`}>
            <Text className="bg-sky-200 px-1">one</Text>
            <Text className="bg-sky-300 px-1">two</Text>
            <Text className="bg-sky-400 px-1">three</Text>
        </View>
    )
}

function Variations(): PdfElement {
    return (
        <View className="grid grid-cols-3 gap-3">
            <Boxes classes="space-y-2" />
            <Boxes classes="space-y-2 space-y-reverse" />
            <Boxes classes="divide-y-4 divide-double divide-rose-600" />
            <Boxes classes="flex space-x-3 divide-x-2 divide-dashed" />
            <Boxes
                dir="rtl"
                classes="flex space-x-3 divide-x-2 divide-dashed"
            />
            <Boxes classes="flex flex-row-reverse space-x-3 space-x-reverse divide-x-4 divide-x-reverse divide-amber-500" />
            <View className="space-y-2 divide-y divide-rose-600 bg-sky-50">
                <Text className="bg-sky-200">Space below</Text>
                <Text className="mb-0 bg-sky-300">None, mb-0</Text>
                <Text className="border-b-4 border-b-teal-600 bg-sky-200">
                    A line of its own
                </Text>
                <Text className="bg-sky-300">The last one</Text>
            </View>
            <View className="columns-2 gap-2 space-y-1 divide-y divide-gray-500 bg-sky-50">
                {['a', 'b', 'c', 'd', 'e'].map((name) => (
                    <Text key={name}>{`Entry ${name}`}</Text>
                ))}
            </View>
            <View className="grid grid-cols-2 divide-x divide-y divide-gray-500 bg-sky-50">
                {['a', 'b', 'c', 'd'].map((name) => (
                    <Text key={name} className="p-1">
                        {`Cell ${name}`}
                    </Text>
                ))}
            </View>
        </View>
    )
}

function Rows(): PdfElement {
    return (
        <Table
            columns={[
                { width: '1fr' },
                { width: '1fr' },
                { width: '20mm', align: 'right' },
            ]}
            className="divide-y divide-gray-400 border border-gray-400"
            cellClassName="px-2 py-1"
        >
            <Row header className="divide-x divide-white bg-gray-700">
                <Cell className="text-white">Article</Cell>
                <Cell className="text-white">Storage</Cell>
                <Cell className="text-white">Stock</Cell>
            </Row>
            <Row className="divide-x divide-gray-400">
                <Cell>Bolts</Cell>
                <Cell>Hall 1</Cell>
                <Cell>1200</Cell>
            </Row>
            <Row className="divide-x divide-gray-400">
                <Cell colSpan={2}>Hinges, on order</Cell>
                <Cell>64</Cell>
            </Row>
            <Row footer className="font-bold">
                <Cell colSpan={2}>Total</Cell>
                <Cell>1264</Cell>
            </Row>
        </Table>
    )
}

export function SpaceDivide(): PdfElement {
    return (
        <Document title="Space and lines between children" lang="en" tagged>
            <Page
                size={{ width: 420, height: 650 }}
                className="p-[10mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Space and lines between children
                </Text>
                <Heading>A price list</Heading>
                <PriceList />
                <Heading>Figures</Heading>
                <Figures />
                <Heading>Overlapping circles</Heading>
                <View className="flex justify-between">
                    <Circles classes="-space-x-2" />
                    <Circles classes="flex-row-reverse -space-x-2 space-x-reverse" />
                    <Circles classes="space-x-1.5" />
                </View>
                <Heading>Variations</Heading>
                <Variations />
                <Heading>Rows and cells</Heading>
                <Rows />
            </Page>
            <Page
                size={{ width: 420, height: 230 }}
                className="space-y-2 p-[10mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Across pages
                </Text>
                <Table
                    data={bookings}
                    columns={[
                        { key: 'day', header: 'Day', width: '25mm' },
                        { key: 'text', header: 'Text', width: '1fr' },
                        {
                            key: 'amount',
                            header: 'Amount',
                            width: '30mm',
                            align: 'right',
                            format: euro,
                            sum: true,
                        },
                    ]}
                    className="divide-y divide-gray-300"
                    headerClassName="divide-x divide-white bg-gray-200 font-bold"
                    rowClassName="divide-x divide-dotted divide-gray-400"
                    cellClassName="px-2 py-0.5"
                    totals={{ label: 'Total', className: 'font-bold' }}
                    runningTotals={{
                        carryForwardLabel: 'Carried forward',
                        broughtForwardLabel: 'Brought forward',
                        className: 'italic',
                    }}
                />
                <View className="space-y-1.5 divide-y divide-teal-600">
                    {bookings.slice(0, 14).map(({ day, text }) => (
                        <Text key={day}>{`${day}: ${text}`}</Text>
                    ))}
                </View>
            </Page>
        </Document>
    )
}
