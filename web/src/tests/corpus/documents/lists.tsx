// The markers of lists: numbers, letters and symbols in front of the item or
// in its first line, colors and fonts of their own, nested lists, items with
// several boxes, without text and with own markers, a number to start from,
// lists in a table, in columns, from right to left, and one that goes on on
// the next page.
import {
    Cell,
    Document,
    Header,
    Link,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const steps = [
    'Remove the cover and check the seal.',
    'Fill the tank up to the mark. The mark is on the left, below the valve, and the water must not be warmer than 40 °C.',
    'Close the cover until it clicks.',
    'Switch the device on and wait for the green light.',
]

function List({
    title,
    className,
    start,
    items = ['First item', 'Second item', 'Third item'],
}: {
    title: string
    className: string
    start?: number
    items?: readonly PdfNode[]
}): PdfElement {
    return (
        <View className="break-inside-avoid">
            <Text className="mb-1 text-xs text-gray-500">{title}</Text>
            <View role="list" className={className} start={start}>
                {items.map((item) => (
                    <Text role="listitem">{item}</Text>
                ))}
            </View>
        </View>
    )
}

export function Lists(): PdfElement {
    return (
        <Document title="Lists" lang="en" standard="pdf-ua-1">
            <Page size="A5" className="p-[12mm] text-[9pt] leading-[13pt]">
                <Header className="px-[12mm] pt-[5mm] pb-2 text-[7pt]">
                    <View
                        role="list"
                        className="flex flex-row gap-6 list-disc list-inside"
                    >
                        <Text role="listitem">Manual</Text>
                        <Text role="listitem">Lists of the device</Text>
                    </View>
                </Header>
                <Text role="h1" className="mt-2 mb-3 text-lg font-bold">
                    Lists
                </Text>
                <View className="grid grid-cols-3 gap-x-6 gap-y-3">
                    <List title="list-disc" className="list-disc pl-5" />
                    <List
                        title="list-[circle]"
                        className="list-[circle] pl-5"
                    />
                    <List
                        title="list-[square]"
                        className="list-[square] pl-5"
                    />
                    <List title="list-decimal" className="list-decimal pl-5" />
                    <List
                        title="list-[lower-alpha]"
                        className="list-[lower-alpha] pl-5"
                        start={26}
                    />
                    <List
                        title="list-[upper-roman]"
                        className="list-[upper-roman] pl-7"
                        start={7}
                    />
                    <List
                        title="marker:*"
                        className="list-decimal pl-5 marker:font-bold marker:text-rose-600"
                    />
                    <List
                        title="list-['»_']"
                        className="list-['»_'] pl-5 marker:text-teal-600"
                    />
                    <List
                        title="A larger marker"
                        className="list-decimal pl-7 marker:text-xl marker:text-sky-700"
                    />
                    <List
                        title="list-inside"
                        className="list-decimal list-inside"
                        start={98}
                        items={['Short', 'Longer, so that it needs two lines']}
                    />
                    <List
                        title="list-inside list-disc"
                        className="list-disc list-inside"
                        items={['Short', 'Longer, so that it needs two lines']}
                    />
                    <View dir="rtl">
                        <List
                            title="Right to left"
                            className="list-decimal pr-5 marker:text-rose-600"
                            items={['First', 'Second', 'Third']}
                        />
                    </View>
                </View>

                <Text role="h2" className="mt-4 mb-1 font-bold">
                    Nested
                </Text>
                <View
                    role="list"
                    className="list-decimal space-y-1 pl-5 marker:text-gray-500"
                >
                    <View role="listitem">
                        <Text>Documents</Text>
                        <View role="list" className="list-disc pl-4">
                            <Text role="listitem">
                                Passport,{' '}
                                <Link href="https://example.com">details</Link>
                            </Text>
                            <View role="listitem">
                                <View
                                    role="list"
                                    className="list-[circle] pl-4"
                                >
                                    <Text role="listitem">
                                        In the first line of its parent
                                    </Text>
                                    <Text role="listitem">Below it</Text>
                                </View>
                            </View>
                        </View>
                    </View>
                    <View
                        role="listitem"
                        className="rounded-sm border border-gray-300 bg-gray-50 p-2"
                    >
                        <Text className="text-xs">
                            A box with a smaller text
                        </Text>
                        <Text className="text-xs">and a second one.</Text>
                    </View>
                    <View role="listitem">
                        <View className="mb-1 h-3 w-20 bg-teal-600" />
                        <Text>The first line of text is below the bar.</Text>
                    </View>
                    <View role="listitem" />
                    <View role="listitem">
                        <View className="h-6 w-20 bg-amber-500" />
                    </View>
                    <Text role="listitem" className="list-none">
                        Counted, but without a marker
                    </Text>
                    <Text role="listitem" className="text-right">
                        The marker stays on the left
                    </Text>
                </View>

                <Text role="h2" className="mt-4 mb-1 font-bold keep-with-next">
                    Steps
                </Text>
                <View role="list" className="list-decimal space-y-1 pl-5">
                    {steps.map((step) => (
                        <Text role="listitem">{step}</Text>
                    ))}
                </View>

                <Table
                    className="mt-4"
                    columns={[{ width: '40%' }, { width: '60%' }]}
                >
                    <Row header>
                        <Cell className="border border-gray-400 p-1.5">
                            Part
                        </Cell>
                        <Cell className="border border-gray-400 p-1.5">
                            Steps
                        </Cell>
                    </Row>
                    <Row>
                        <Cell className="border border-gray-400 p-1.5">
                            Valve
                        </Cell>
                        <Cell className="border border-gray-400 p-1.5">
                            <View role="list" className="list-disc pl-4">
                                <Text role="listitem">Open</Text>
                                <Text role="listitem">Clean</Text>
                            </View>
                        </Cell>
                    </Row>
                </Table>

                <View
                    role="list"
                    className="mt-4 columns-2 list-[decimal-leading-zero] gap-6 pl-6"
                >
                    {steps.map((step) => (
                        <Text role="listitem">{step}</Text>
                    ))}
                </View>

                <View role="list" className="mt-4 space-y-1">
                    <View role="listitem" className="flex flex-row gap-2">
                        <Text role="label" className="w-6 text-teal-700">
                            §1
                        </Text>
                        <Text className="flex-1">
                            A marker of one's own, as before
                        </Text>
                    </View>
                </View>
            </Page>
        </Document>
    )
}
