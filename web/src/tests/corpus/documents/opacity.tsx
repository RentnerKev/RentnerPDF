// Opacity of whole boxes: overlapping colors and text blend with the page
// once per box. Boxes with outlines and clips, nested boxes, text and spans,
// images and drawings, table rows and cells, positioned boxes, a box over a
// page break, a header, and a page that fades with everything on it.
import {
    Cell,
    Document,
    Image,
    Page,
    Row,
    Svg,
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
        <View className="mt-3">
            <Text role="h2" className="mb-1 text-[9pt] font-bold text-teal-800">
                {title}
            </Text>
            {children}
        </View>
    )
}

/** A box whose parts overlap: a group shows none of them through another. */
function Sample({ className }: { className: string }): PdfElement {
    return (
        <View
            className={`relative h-12 w-20 border-2 border-red-700 bg-red-300 p-1 ${className}`}
        >
            <Text>{className.split(' ')[0]}</Text>
            <View className="absolute right-1 bottom-1 h-6 w-12 bg-blue-600">
                <Text className="text-white">Over</Text>
            </View>
        </View>
    )
}

const entries = ['Consulting', 'Travel', 'Hosting', 'Support'] as const

function Entries(): PdfElement {
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '25mm', align: 'right' }]}
            cellClassName="border-b border-gray-400 px-1 py-0.5"
        >
            <Row header className="bg-teal-800 text-white opacity-80">
                <Cell>Entry</Cell>
                <Cell>State</Cell>
            </Row>
            {entries.map((name, index) => (
                <Row
                    className={`bg-amber-100 ${index % 2 === 1 ? 'opacity-40' : ''}`}
                >
                    <Cell>{name}</Cell>
                    <Cell className={index === 2 ? 'opacity-30' : ''}>
                        {index % 2 === 1 ? 'Archived' : 'Open'}
                    </Cell>
                </Row>
            ))}
        </Table>
    )
}

export function Opacity(): PdfElement {
    return (
        <Document title="Opacity" lang="en" tagged>
            <Page
                size="A5"
                className="p-[10mm] text-[8pt]"
                header={
                    <Text className="mb-2 bg-gray-300 px-1 opacity-60">
                        Header at 60 %
                    </Text>
                }
            >
                <Text role="h1" className="text-sm font-bold">
                    Opacity
                </Text>
                <Section title="Boxes">
                    <View className="flex flex-row gap-3 bg-lime-100 p-2">
                        <Sample className="opacity-100" />
                        <Sample className="opacity-75" />
                        <Sample className="opacity-50" />
                        <Sample className="opacity-[0.15]" />
                        <Sample className="opacity-0" />
                    </View>
                    <View className="mt-2 flex flex-row gap-3 bg-lime-100 p-2">
                        <Sample className="opacity-50 overflow-hidden rounded-xl" />
                        <Sample className="opacity-50 outline-2 outline-offset-2 outline-black" />
                        <View className="bg-red-300 p-2 opacity-60">
                            <View className="bg-blue-600 p-2 opacity-60">
                                <Text className="text-white opacity-60">
                                    Nested
                                </Text>
                            </View>
                        </View>
                        <View
                            style={{ opacity: 0.35 }}
                            className="bg-black p-2"
                        >
                            <Text className="text-white">Style</Text>
                        </View>
                    </View>
                </Section>
                <Section title="Text">
                    <Text className="opacity-50">
                        A faded paragraph with an{' '}
                        <Text className="bg-yellow-300 underline">
                            underlined run
                        </Text>{' '}
                        on its background.
                    </Text>
                    <Text className="mt-1 bg-sky-100">
                        Dark text with a{' '}
                        <Text className="bg-red-300 line-through opacity-40">
                            faded run that is long enough for a line break and
                            holds{' '}
                            <Text className="bg-blue-600 text-white opacity-50">
                                another one
                            </Text>{' '}
                            inside
                        </Text>{' '}
                        and dark text again.
                    </Text>
                </Section>
                <Section title="Images and drawings">
                    <View className="flex flex-row gap-3">
                        <Image
                            src={corpusImage('images/photo.jpg')}
                            alt="A faded photo"
                            className="h-10 w-16 border border-black opacity-40"
                        />
                        <Image
                            src={corpusImage('images/rgba.png')}
                            alt="A faded image with transparent parts"
                            className="h-10 w-10 rounded-full opacity-60"
                        />
                        <Svg
                            src={corpusImage('images/chart.svg')}
                            alt="A faded chart"
                            className="h-10 w-20 opacity-50"
                        />
                    </View>
                </Section>
                <Section title="Table rows and cells">
                    <Entries />
                </Section>
                <Section title="Positioned boxes">
                    <View className="relative h-10 bg-lime-100">
                        <View className="h-8 w-24 bg-red-300 opacity-50">
                            <Text>In the box</Text>
                            <Text className="absolute top-3 left-16 bg-blue-600 px-1 text-white">
                                Outside of it
                            </Text>
                        </View>
                    </View>
                </Section>
                <View className="mt-3 bg-amber-200 p-2 opacity-50 outline-2 outline-amber-700">
                    {Array.from({ length: 12 }, (_, index) => (
                        <Text className="mb-1 bg-white">
                            Line {index + 1} of a faded box over a page break
                        </Text>
                    ))}
                </View>
            </Page>
            <Page
                size="A5"
                className="bg-sky-200 p-[10mm] text-[8pt] opacity-50"
                footer={<Text className="bg-gray-800 text-white">Footer</Text>}
            >
                <Text role="h2" className="bg-black text-white">
                    A page at 50 % with its background and footer
                </Text>
                <Sample className="mt-2 opacity-50" />
            </Page>
        </Document>
    )
}
