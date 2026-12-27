// `items-baseline` and `self-baseline`: a price with small units, labels next
// to values, boxes with padding, borders and boxes in them, pictures, a table,
// flex rows and columns in a row, wrapped, reversed and right-to-left rows,
// grids, and a row that goes to the next page as a whole.
import {
    Cell,
    Document,
    Image,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const box = 'border border-gray-300'

const values = [
    ['Orders', '1,284', 'text-xl'],
    ['Open since the last delivery', '97', 'text-base leading-none'],
    ['Total', '12,480.00', 'text-2xl font-bold'],
] as const

function Heading({ children }: { children: string }): PdfElement {
    return (
        <Text role="h2" className="mt-4 mb-1.5 font-bold keep-with-next">
            {children}
        </Text>
    )
}

function Price({ className = '' }: { className?: string }): PdfElement {
    return (
        <View className={`flex items-baseline gap-1 ${className}`}>
            <Text>from</Text>
            <Text className="text-3xl font-bold">480</Text>
            <Text className="text-xs">EUR per month</Text>
        </View>
    )
}

function Texts(): PdfElement {
    return (
        <>
            <Heading>Texts of several sizes</Heading>
            <View className="grid grid-cols-3 gap-2">
                <Price className={box} />
                <Price className={`h-14 ${box}`} />
                <Price className={`flex-row-reverse ${box}`} />
            </View>
            <View className="mt-2 divide-y divide-gray-300">
                {values.map(([label, value, size]) => (
                    <View
                        key={label}
                        className="flex items-baseline justify-between py-1"
                    >
                        <Text>{label}</Text>
                        <Text className={size}>{value}</Text>
                    </View>
                ))}
            </View>
            <View className="mt-2 grid grid-cols-[auto_1fr_auto] items-baseline gap-x-2 bg-gray-100">
                {values.map(([label, value, size]) => (
                    <>
                        <Text className="font-bold">{label}</Text>
                        <Text>A note that takes more than one line here</Text>
                        <Text className={`text-right ${size}`}>{value}</Text>
                    </>
                ))}
            </View>
        </>
    )
}

function Boxes(): PdfElement {
    return (
        <>
            <Heading>Boxes with their first line</Heading>
            <View className={`flex items-baseline gap-2 ${box}`}>
                <Text className="text-xl">Row</Text>
                <Text className="border-2 border-sky-600 px-2 py-1.5">
                    Padding
                </Text>
                <View className="bg-sky-200 p-1">
                    <View className="h-2 bg-sky-600" />
                    <Text>Below a line</Text>
                    <Text>and more</Text>
                </View>
                <View className="flex h-14 items-center bg-sky-200">
                    <Text className="text-xs">In the middle</Text>
                </View>
                <Image
                    src={corpusImage('images/rgb.png')}
                    alt="On the line"
                    className="h-5 w-5"
                />
                <Table className="w-[60pt] bg-sky-200">
                    {['Table', 'Second'].map((name) => (
                        <Row key={name}>
                            <Cell className="px-1 pb-0.5">{name}</Cell>
                        </Row>
                    ))}
                </Table>
                <Text className="self-start text-xs">Top</Text>
                <Text className="my-auto text-xs">Middle</Text>
            </View>
        </>
    )
}

function Rows(): PdfElement {
    const words = ['One', 'two', 'three', 'four', 'five', 'six', 'seven']
    const sizes = ['text-xs', 'text-xl', 'text-sm p-1 bg-sky-200']
    const tags = words.map((word, index) => (
        <Text key={word} className={sizes[index % sizes.length]}>
            {word}
        </Text>
    ))
    return (
        <>
            <Heading>Several rows</Heading>
            <View className="grid grid-cols-3 gap-2">
                <View
                    className={`flex flex-wrap items-baseline gap-x-2 ${box}`}
                >
                    {tags}
                </View>
                <View
                    className={`flex flex-wrap-reverse items-baseline gap-x-2 ${box}`}
                >
                    {tags}
                </View>
                <View
                    dir="rtl"
                    className={`grid grid-cols-3 items-baseline gap-x-2 ${box}`}
                >
                    {tags}
                </View>
            </View>
        </>
    )
}

export function Baselines(): PdfElement {
    return (
        <Document title="Baselines" lang="en">
            <Page
                size={{ width: 420, height: 440 }}
                className="p-[10mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Baselines
                </Text>
                <Texts />
                <Boxes />
                <Rows />
                <Heading>A row on the next page</Heading>
                <Price className={`${box} py-3`} />
            </Page>
        </Document>
    )
}
