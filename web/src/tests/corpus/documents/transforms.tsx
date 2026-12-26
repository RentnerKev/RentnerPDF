// Transforms: rotated, scaled, moved and skewed boxes with their origins, on
// top of each other and in one another, with borders, corners, clips, opacity,
// gradients, images, drawings and links, as table rows and cells, in a box
// over a page break and in a header. The places they leave stay visible.
import {
    Cell,
    Document,
    Image,
    Link,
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
        <View className="mt-2">
            <Text role="h2" className="mb-2 text-[9pt] font-bold text-teal-800">
                {title}
            </Text>
            <View className="flex flex-row gap-5 px-2">{children}</View>
        </View>
    )
}

/** A box over the place that the layout keeps for it. */
function Sample({
    className,
    children,
}: {
    className: string
    children?: PdfNode
}): PdfElement {
    return (
        <View className="h-9 w-14 bg-gray-300">
            <View
                className={`h-9 w-14 border border-blue-900 bg-blue-300/60 p-0.5 text-[6pt] ${className}`}
            >
                {children ?? (
                    <Text>{className.split(' ').slice(0, 2).join(' ')}</Text>
                )}
            </View>
        </View>
    )
}

function Entries(): PdfElement {
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '20mm', align: 'right' }]}
            className="w-[60mm]"
            cellClassName="border-b border-gray-400 px-1 py-0.5"
        >
            <Row header className="bg-teal-800 text-white">
                <Cell>Entry</Cell>
                <Cell>State</Cell>
            </Row>
            <Row className="bg-amber-100">
                <Cell>Consulting</Cell>
                <Cell className="-rotate-12 bg-lime-200">Turned</Cell>
            </Row>
            <Row className="translate-x-4 rotate-3 bg-rose-200">
                <Cell>Travel</Cell>
                <Cell>Moved</Cell>
            </Row>
            <Row className="bg-amber-100">
                <Cell>Hosting</Cell>
                <Cell>Open</Cell>
            </Row>
        </Table>
    )
}

export function Transforms(): PdfElement {
    return (
        <Document title="Transforms" lang="en" tagged>
            <Page
                size="A5"
                className="p-[10mm] text-[8pt]"
                header={
                    <Text className="mb-2 ml-[80mm] w-[40mm] rotate-2 bg-gray-300 px-1">
                        Turned header
                    </Text>
                }
            >
                <Text role="h1" className="text-sm font-bold">
                    Transforms
                </Text>
                <Section title="Rotation and origin">
                    <Sample className="rotate-12" />
                    <Sample className="-rotate-90" />
                    <Sample className="rotate-[0.1turn]" />
                    <Sample className="origin-top-left rotate-6" />
                    <Sample className="origin-[80%_4pt] -rotate-12" />
                </Section>
                <Section title="Scale, translation and skew">
                    <Sample className="scale-75" />
                    <Sample className="-scale-x-100" />
                    <Sample className="origin-bottom scale-x-125 scale-y-50" />
                    <Sample className="translate-x-2 -translate-y-1/4" />
                    <Sample className="skew-x-12 -skew-y-3" />
                </Section>
                <Section title="Nested boxes, corners, clips and opacity">
                    <Sample className="rotate-12">
                        <View className="-rotate-12 bg-white">
                            <Text className="origin-left scale-150">Level</Text>
                        </View>
                    </Sample>
                    <Sample className="rotate-6 rounded-xl border-4 border-dashed" />
                    <Sample className="rotate-6 overflow-hidden rounded-xl outline-2 outline-offset-1 outline-black">
                        <Text className="-rotate-12 bg-amber-300 text-[14pt]">
                            Clipped
                        </Text>
                    </Sample>
                    <Sample className="-rotate-6 bg-linear-to-r from-sky-300 to-rose-500 opacity-50" />
                    <Sample className="relative scale-90 rotate-3">
                        <Text className="absolute -right-2 -bottom-2 rotate-45 bg-red-700 text-white">
                            New
                        </Text>
                    </Sample>
                </Section>
                <Section title="Images, drawings and links">
                    <Image
                        src={corpusImage('images/photo.jpg')}
                        alt="A turned photo"
                        className="h-9 w-14 rotate-12 border border-black"
                    />
                    <Svg
                        src={corpusImage('images/chart.svg')}
                        alt="A mirrored chart"
                        className="h-9 w-18 -scale-x-100"
                    />
                    <Link href="https://example.com/" className="-rotate-12">
                        <Text className="text-blue-700 underline">
                            A turned link
                        </Text>
                    </Link>
                    <Text className="w-20 rotate-6">
                        Several lines of <Text className="italic">text</Text> in
                        a{' '}
                        <Text className="bg-yellow-200 font-bold">
                            paragraph
                        </Text>
                    </Text>
                </Section>
                <Section title="Table rows and cells">
                    <Entries />
                    <View className="relative h-16 w-20 border border-gray-400">
                        <Text className="absolute bottom-0 left-0 origin-bottom-left translate-x-full -rotate-90 text-[6pt] whitespace-nowrap">
                            Vertical label
                        </Text>
                    </View>
                </Section>
                <View className="mt-3 rotate-2 border border-amber-700 bg-amber-200 p-2">
                    {Array.from({ length: 12 }, (_, index) => (
                        <Text className="mb-1 bg-white">
                            Line {index + 1} of a turned box over a page break
                        </Text>
                    ))}
                </View>
                <Text className="mt-2">The text after the box</Text>
                <View className="absolute inset-0 flex items-center justify-center">
                    <Text className="-rotate-45 text-[60pt] font-bold text-red-700/20">
                        Draft
                    </Text>
                </View>
            </Page>
        </Document>
    )
}
