// Box layout from `className`: spacing, sizing, backgrounds and borders,
// flex rows and columns with justify/align/wrap/grow, grids with fixed,
// fractional and auto tracks, spans and gaps, and images (JPEG, PNG with
// alpha, GIF, WebP) with object-fit.
import { Document, Image, Page, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const justify = [
    'justify-start',
    'justify-center',
    'justify-end',
    'justify-between',
    'justify-around',
    'justify-evenly',
] as const

const align = [
    'items-start',
    'items-center',
    'items-end',
    'items-stretch',
] as const

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="section" className="mt-3 flex flex-col gap-1.5">
            <Text
                role="h2"
                className="text-xs font-bold tracking-wide text-gray-500 uppercase"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

function Figure({
    caption,
    children,
}: {
    caption: string
    children?: PdfNode
}): PdfElement {
    return (
        <View
            role="figure"
            alt={`Sample image: ${caption}`}
            className="flex flex-col items-center gap-1"
        >
            {children}
            <Text className="text-xs text-gray-600">{caption}</Text>
        </View>
    )
}

function Chip({
    label,
    className,
}: {
    label: string
    className?: string
}): PdfElement {
    return (
        <View
            className={`rounded border border-sky-700 bg-sky-100 px-2 py-0.5 ${className ?? ''}`}
        >
            <Text className="text-xs text-sky-900">{label}</Text>
        </View>
    )
}

export function FlexGrid(): PdfElement {
    return (
        <Document title="Flex and grid" lang="en">
            <Page size="A4" className="bg-white p-[12mm] text-sm text-gray-900">
                <Text role="h1" className="text-2xl font-bold">
                    Flex and grid
                </Text>

                <Section title="Justify content">
                    {justify.map((value) => (
                        <View
                            key={value}
                            className={`flex flex-row ${value} bg-gray-100 p-1`}
                        >
                            <Chip label={value} />
                            <Chip label="B" />
                            <Chip label="C" />
                        </View>
                    ))}
                </Section>

                <Section title="Align items">
                    <View className="grid grid-cols-4 gap-2">
                        {align.map((value) => (
                            <View
                                key={value}
                                className={`flex h-[18mm] flex-row gap-1 ${value} bg-amber-50 p-1`}
                            >
                                <View className="bg-amber-400 px-1 py-2">
                                    <Text className="text-xs">{value}</Text>
                                </View>
                                <View className="bg-amber-600 px-1">
                                    <Text className="text-xs text-white">
                                        B
                                    </Text>
                                </View>
                            </View>
                        ))}
                    </View>
                </Section>

                <Section title="Wrap, grow, shrink and basis">
                    <View className="flex flex-row flex-wrap gap-1 border border-dashed border-gray-400 p-1">
                        {Array.from({ length: 14 }, (_, index) => (
                            <Chip
                                key={index}
                                label={`Item ${index + 1}`}
                                className="w-[24mm]"
                            />
                        ))}
                    </View>
                    <View className="flex flex-row gap-1">
                        <View className="grow bg-emerald-200 p-1">
                            <Text className="text-xs">grow</Text>
                        </View>
                        <View className="basis-1/3 bg-emerald-400 p-1">
                            <Text className="text-xs">basis-1/3</Text>
                        </View>
                        <View className="w-[30mm] shrink-0 bg-emerald-600 p-1">
                            <Text className="text-xs text-white">
                                w-[30mm] shrink-0
                            </Text>
                        </View>
                    </View>
                    <View className="flex flex-col items-center gap-1 bg-gray-100 p-1">
                        <View className="w-1/2 bg-violet-200 p-1">
                            <Text className="text-center text-xs">
                                w-1/2 in a centered column
                            </Text>
                        </View>
                        <View className="mx-auto max-w-[60mm] min-w-[40mm] bg-violet-400 px-2 py-1">
                            <Text className="text-xs text-white">
                                mx-auto max-w-[60mm]
                            </Text>
                        </View>
                    </View>
                </Section>

                <Section title="Grid tracks and spans">
                    <View className="grid grid-cols-3 gap-2">
                        <View className="col-span-2 bg-rose-100 p-2">
                            <Text className="text-xs">col-span-2</Text>
                        </View>
                        <View className="row-span-2 bg-rose-300 p-2">
                            <Text className="text-xs">row-span-2</Text>
                        </View>
                        <View className="bg-rose-200 p-2">
                            <Text className="text-xs">cell</Text>
                        </View>
                        <View className="bg-rose-200 p-2">
                            <Text className="text-xs">cell</Text>
                        </View>
                    </View>
                    <View className="grid grid-cols-[30mm_1fr_auto] gap-x-3 gap-y-1 border-t border-b border-gray-300 py-1 text-xs">
                        <Text className="font-bold">30mm</Text>
                        <Text className="font-bold">1fr</Text>
                        <Text className="font-bold">auto</Text>
                        <Text>Fixed track</Text>
                        <Text>
                            A fractional track takes the remaining width and
                            wraps longer text onto further lines when needed.
                        </Text>
                        <Text className="text-right">12,00 €</Text>
                    </View>
                </Section>

                <Section title="Borders, padding and opacity">
                    <View className="flex flex-row gap-3">
                        <View className="border-4 border-blue-600 p-2">
                            <Text className="text-xs">border-4</Text>
                        </View>
                        <View className="border-t-4 border-l-2 border-t-red-500 border-l-gray-900 p-2">
                            <Text className="text-xs">mixed sides</Text>
                        </View>
                        <View className="bg-blue-600/50 p-2">
                            <Text className="text-xs">bg-blue-600/50</Text>
                        </View>
                        <View className="bg-gray-900 px-4 py-3">
                            <Text className="text-xs text-white">
                                px-4 py-3
                            </Text>
                        </View>
                        <View className="ml-auto size-[12mm] bg-lime-500" />
                    </View>
                </Section>

                <Section title="Images">
                    <View className="flex flex-row items-end gap-4">
                        <Figure caption="JPEG object-cover">
                            <Image
                                src={corpusImage('images/photo.jpg')}
                                className="h-[18mm] w-[32mm] object-cover"
                            />
                        </Figure>
                        <Figure caption="JPEG object-contain">
                            <Image
                                src={corpusImage('images/photo.jpg')}
                                className="h-[18mm] w-[32mm] bg-gray-200 object-contain"
                            />
                        </Figure>
                        <Figure caption="PNG alpha on rose">
                            <View className="bg-rose-300 p-1">
                                <Image
                                    src={corpusImage('images/rgba.png')}
                                    className="size-[16mm]"
                                />
                            </View>
                        </Figure>
                        <Figure caption="GIF, natural size">
                            <Image src={corpusImage('images/frames.gif')} />
                        </Figure>
                        <Figure caption="WebP w-[20mm]">
                            <Image
                                src={corpusImage('images/lossless.webp')}
                                className="w-[20mm]"
                            />
                        </Figure>
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
