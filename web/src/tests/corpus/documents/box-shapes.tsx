// The shape of boxes: `aspect-*` with one known side, with content, as flex
// and grid items and on images, and `outline-*` in every style, with offsets,
// along rounded corners, over neighbours, inside clips and across a page
// break.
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
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View className="mt-3 flex flex-col gap-2">
            <Text className="text-[9pt] font-bold text-teal-800">{title}</Text>
            {children}
        </View>
    )
}

function Shape({
    className,
    children,
}: {
    className: string
    children?: PdfNode
}): PdfElement {
    return (
        <View className={`bg-teal-100 ${className}`}>
            <Text className="text-[6pt]">
                {className.replace('shrink-0 ', '')}
            </Text>
            {children}
        </View>
    )
}

const outlines = [
    'outline',
    'outline-2',
    'outline-4 outline-dashed',
    'outline-4 outline-dotted',
    'outline-4 outline-double',
    'outline-2 outline-offset-4',
    'outline-2 -outline-offset-4',
    'outline-2 outline-none',
] as const

function AspectRatios(): PdfElement {
    const pattern = corpusImage('images/rgb.png')
    return (
        <>
            <Section title="The width sets the height, the height sets the width">
                <View className="flex flex-row items-start gap-3">
                    <Shape className="aspect-square w-20" />
                    <Shape className="aspect-video w-32" />
                    <Shape className="aspect-3/2 h-16" />
                    <Shape className="aspect-[1/2] w-12" />
                    <Shape className="aspect-square h-20 max-w-10" />
                </View>
            </Section>
            <Section title="Content, padding and hidden overflow">
                <View className="flex flex-row items-start gap-3">
                    <Shape className="aspect-square w-20 border-4 border-teal-700 p-2" />
                    <Shape className="aspect-square w-16">
                        <Text className="text-[8pt]">
                            Longer content makes the box taller than its ratio.
                        </Text>
                    </Shape>
                    <Shape className="aspect-square w-16 overflow-hidden">
                        <Text className="text-[8pt]">
                            Hidden overflow keeps the ratio of the box as is.
                        </Text>
                    </Shape>
                </View>
            </Section>
            <Section title="Flex items: stretched, growing, in a column">
                <View className="flex h-16 flex-row gap-3">
                    <Shape className="aspect-video" />
                    <Shape className="aspect-square" />
                    <View className="flex w-24 flex-col gap-1">
                        <Shape className="aspect-[4]" />
                        <Shape className="aspect-[4] w-1/2" />
                    </View>
                </View>
                <View className="flex flex-row items-start gap-3">
                    <Shape className="aspect-[4] flex-1" />
                    <Shape className="aspect-[4] flex-1" />
                </View>
            </Section>
            <Section title="Grid items fill the column">
                <View className="grid grid-cols-6 gap-3">
                    <Shape className="aspect-square" />
                    <Shape className="aspect-video" />
                    <Shape className="aspect-[2] self-end" />
                    <View className="h-20 bg-gray-100" />
                </View>
            </Section>
            <Section title="Images: own ratio, aspect-square, with object-cover, aspect-[3]">
                <View className="flex flex-row items-start gap-3">
                    <Image src={pattern} alt="Test pattern" className="w-20" />
                    <Image
                        src={pattern}
                        alt="Test pattern"
                        className="aspect-square w-20"
                    />
                    <Image
                        src={pattern}
                        alt="Test pattern"
                        className="aspect-square w-20 object-cover"
                    />
                    <Image
                        src={pattern}
                        alt="Test pattern"
                        className="aspect-[3] h-10 object-contain bg-gray-100"
                    />
                </View>
            </Section>
        </>
    )
}

function Outlines(): PdfElement {
    return (
        <>
            <Section title="Width, style and offset">
                <View className="grid grid-cols-4 gap-6 px-3">
                    {outlines.map((outline) => (
                        <Shape
                            key={outline}
                            className={`h-12 outline-red-600 ${outline}`}
                        />
                    ))}
                </View>
            </Section>
            <Section title="Rounded corners">
                <View className="grid grid-cols-4 gap-6 px-3">
                    <Shape className="h-12 rounded-lg p-2 outline-2" />
                    <Shape className="h-12 rounded-lg p-2 outline-4 outline-offset-4 outline-dashed" />
                    <Shape className="h-12 rounded-full p-3 outline-2 outline-offset-2" />
                    <Shape className="h-12 rounded-tl-3xl p-2 outline-6 outline-double" />
                </View>
            </Section>
            <Section title="Over later boxes, below positioned ones, inside a clip">
                <View className="flex flex-row gap-6 px-3">
                    <View className="w-28">
                        <Shape className="h-8 outline-4 outline-amber-500" />
                        <View className="h-8 bg-gray-200" />
                    </View>
                    <Shape className="relative h-16 w-28 outline-4 outline-amber-500">
                        <Text className="absolute -top-2 -right-2 bg-gray-800 px-1 text-[8pt] text-white">
                            Badge
                        </Text>
                    </Shape>
                    <View className="h-16 w-28 overflow-hidden bg-gray-100 pt-4 pl-4 outline-1">
                        <Shape className="h-20 w-28 outline-4 outline-amber-500" />
                    </View>
                </View>
            </Section>
            <Section title="Table rows and cells">
                <Table>
                    {['First', 'Second', 'Third'].map((name) => (
                        <Row
                            key={name}
                            className={
                                name === 'Second'
                                    ? 'bg-gray-100 outline-2 outline-teal-700'
                                    : 'bg-gray-100'
                            }
                        >
                            <Cell className="p-1 text-[8pt]">{name}</Cell>
                            <Cell
                                className={
                                    name === 'Third'
                                        ? 'bg-white p-1 text-[8pt] outline outline-red-600 outline-dashed'
                                        : 'p-1 text-[8pt]'
                                }
                            >
                                Cell
                            </Cell>
                        </Row>
                    ))}
                </Table>
            </Section>
        </>
    )
}

export function BoxShapes(): PdfElement {
    return (
        <Document title="Box shapes" lang="en">
            <Page size="A5" className="p-[10mm]">
                <AspectRatios />
            </Page>
            <Page size="A5" className="p-[10mm]">
                <Outlines />
            </Page>
            <Page size={{ width: 220, height: 120 }} className="p-4">
                <Text className="rounded-lg p-2 text-[9pt] outline-2 outline-offset-2 outline-teal-700">
                    {Array.from(
                        { length: 12 },
                        (_, line) => `Line ${line + 1} of a box across pages`,
                    ).join('\n')}
                </Text>
            </Page>
        </Document>
    )
}
