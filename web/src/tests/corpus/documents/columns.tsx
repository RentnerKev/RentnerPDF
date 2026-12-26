// `columns-*`: terms and conditions that go on in the first column of the
// next page and end balanced, and a newsletter with columns as wide as asked
// for: a card, a table and a link that are split over columns, a picture, a
// heading and a box that are not, column breaks, columns in right-to-left
// text, in a grid, in a table cell and in the footer of every page.
import {
    Cell,
    Document,
    Image,
    Link,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const clauses = [
    [
        'Scope',
        'These terms apply to every order of the customer. Other terms do not become part of the contract, even if the supplier does not object to them.',
        'Agreements for a single order take precedence over these terms. They have to be made in writing.',
    ],
    [
        'Prices and payment',
        'Prices are net prices in euros, to which the value added tax of the day of delivery is added. Invoices are due within fourteen days without a discount.',
        'The customer can only offset claims that are undisputed or have been established by a court.',
    ],
    [
        'Delivery',
        'Delivery dates are binding only if the supplier has confirmed them in writing. Partial deliveries are possible as long as the customer can use them on their own.',
        'If a delivery is late for reasons that the supplier is not responsible for, the date moves by the length of the delay.',
    ],
    [
        'Retention of title',
        'Goods stay the property of the supplier until they are paid for in full. Until then, the customer has to store them carefully and insure them against fire, water and theft.',
    ],
    [
        'Defects',
        'The customer checks the goods on arrival and reports visible defects within seven days. The supplier can choose between a repair and a replacement.',
        'Claims for defects expire twelve months after the delivery, unless the law asks for a longer period.',
    ],
    [
        'Liability',
        'The supplier is liable without a limit for intent and gross negligence and for injuries to life, body or health. In all other cases, liability is limited to the damage that is typical for the contract.',
    ],
    [
        'Final provisions',
        'If a part of these terms is not valid, the other parts stay in force. The place of jurisdiction is the seat of the supplier.',
    ],
] as const

const article =
    'The new warehouse opened its doors this spring. Every parcel now passes three stations instead of seven, and most orders leave the building on the day they come in.'

const hebrew =
    'שלום עולם, זהו משפט ארוך מספיק כדי להישבר לכמה שורות בתוך העמודות הצרות האלה, מימין לשמאל.'

const stock = [
    ['Bolts', 1200],
    ['Nuts', 950],
    ['Washers', 4100],
    ['Screws', 880],
    ['Hinges', 64],
    ['Brackets', 310],
    ['Anchors', 725],
    ['Rivets', 2300],
    ['Clamps', 415],
    ['Dowels', 5600],
    ['Springs', 98],
    ['Hooks', 1340],
    ['Chains', 27],
    ['Rollers', 180],
] as const

function Terms(): PdfElement {
    return (
        <View className="mt-2 columns-2 gap-[6mm]">
            {clauses.map(([title, ...paragraphs], index) => (
                <View key={title} role="section" className="mb-2">
                    <Text role="h2" className="font-bold keep-with-next">
                        {`${index + 1}. ${title}`}
                    </Text>
                    {paragraphs.map((paragraph) => (
                        <Text
                            key={paragraph}
                            className="mt-1 text-justify hyphens-auto"
                        >
                            {paragraph}
                        </Text>
                    ))}
                </View>
            ))}
        </View>
    )
}

function Newsletter(): PdfElement {
    return (
        <View className="mt-2 columns-[34mm] gap-[5mm]">
            <Text role="h2" className="font-bold keep-with-next">
                A shorter way
            </Text>
            <Text className="mt-1">{article}</Text>
            <View className="my-2 rounded-lg border-2 border-teal-700 bg-linear-to-b from-teal-50 to-teal-200 p-2">
                <Text className="font-bold keep-with-next">In numbers</Text>
                <Text>{`${article} ${article}`}</Text>
            </View>
            <Image
                src={corpusImage('images/photo.jpg')}
                alt="A picture between two paragraphs"
                className="mb-2 w-full rounded-md"
            />
            <Text className="orphans-3 widows-3">
                {`${article} `}
                <Link
                    href="https://example.com/warehouse"
                    className="text-sky-700 underline"
                >
                    More about the way of a parcel through the new building
                </Link>
                .
            </Text>
        </View>
    )
}

function Stock(): PdfElement {
    return (
        <View className="mt-3 columns-3 gap-[5mm]">
            <Table
                columns={[{ width: '1fr' }, { width: 'auto', align: 'right' }]}
                cellClassName="px-1"
            >
                <Row header className="bg-gray-200 font-bold">
                    <Cell>Part</Cell>
                    <Cell>Stock</Cell>
                </Row>
                {stock.map(([part, count]) => (
                    <Row key={part} className="border-b border-gray-300">
                        <Cell>{part}</Cell>
                        <Cell>{String(count)}</Cell>
                    </Row>
                ))}
            </Table>
        </View>
    )
}

function Whole(): PdfElement {
    return (
        <>
            <View className="mt-3 grid grid-cols-2 gap-3">
                <Text className="columns-2 border border-gray-400 p-1.5">
                    {article}
                </Text>
                <View
                    dir="rtl"
                    className="columns-2 border border-gray-400 p-1.5"
                >
                    <Text lang="he">{hebrew}</Text>
                    <Text lang="he" className="mt-1 font-bold">
                        {hebrew}
                    </Text>
                </View>
            </View>
            <Table
                columns={[{ width: '25mm' }, { width: '1fr' }]}
                className="mt-3"
            >
                <Row className="border border-gray-400">
                    <Cell className="p-1.5 align-middle font-bold">
                        In a cell
                    </Cell>
                    <Cell className="columns-3 p-1.5">
                        <Text>One, then a break.</Text>
                        <Text className="break-before-column">Two.</Text>
                        <Text className="break-before-column">
                            Three, with more text than the others.
                        </Text>
                    </Cell>
                </Row>
            </Table>
        </>
    )
}

export function Columns(): PdfElement {
    const footer = (
        <View className="columns-3 border-t border-gray-400 pt-1 text-[6pt] text-gray-600">
            <Text>{'Example Ltd\n1 Sample Street'}</Text>
            <Text className="break-before-column">
                {'info@example.com\nexample.com'}
            </Text>
            <Text className="break-before-column">
                {'Example Bank\nAccount 000000'}
            </Text>
        </View>
    )
    return (
        <Document title="Columns" lang="en" tagged>
            <Page
                size={{ width: 420, height: 298 }}
                footer={footer}
                className="p-[10mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Terms and conditions
                </Text>
                <Terms />
                <Text className="mt-2 border-t border-gray-400 pt-1">
                    Below the balanced columns, the page is as wide as before.
                </Text>
            </Page>
            <Page size="A5" footer={footer} className="p-[10mm] text-[8pt]">
                <Text role="h1" className="text-sm font-bold">
                    Newsletter
                </Text>
                <Newsletter />
                <Stock />
                <Whole />
            </Page>
        </Document>
    )
}
