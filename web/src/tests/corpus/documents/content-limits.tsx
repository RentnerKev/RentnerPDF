// Minimum and maximum sizes that depend on the content (`min`, `max` and
// `fit`) on blocks, flex and grid items, tables and images. The gray boxes
// show the space a box could take.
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
        <View className="mt-3">
            <Text className="mb-1 text-[9pt] font-bold text-teal-800">
                {title}
            </Text>
            {children}
        </View>
    )
}

function Label({ className }: { className: string }): PdfElement {
    return (
        <Text
            className={`border border-teal-600 bg-teal-100 px-1 ${className}`}
        >
            {className}
        </Text>
    )
}

function Item({ className }: { className: string }): PdfElement {
    return (
        <View
            className={`border border-teal-600 bg-teal-100 px-1 ${className}`}
        >
            <Text>{className}</Text>
        </View>
    )
}

export function ContentLimits(): PdfElement {
    const pattern = corpusImage('images/rgb.png')
    return (
        <Document title="Content limits" lang="en">
            <Page size="A5" className="p-[10mm] text-[7pt]">
                <Section title="Blocks">
                    <View className="flex flex-row gap-3">
                        <View className="flex-1 bg-gray-100">
                            <Label className="max-w-min" />
                            <Label className="max-w-fit" />
                            <Label className="max-w-max" />
                            <Label className="max-w-full" />
                        </View>
                        <View className="flex-1 bg-gray-100">
                            <Label className="w-4 min-w-min" />
                            <Label className="w-4 min-w-fit" />
                            <Label className="w-4 min-w-max" />
                            <Label className="w-1/2 min-w-0" />
                        </View>
                    </View>
                </Section>
                <Section title="Flex rows">
                    <View className="flex flex-row gap-2 bg-gray-100">
                        <Item className="flex-1 max-w-fit" />
                        <Item className="flex-1" />
                        <Item className="flex-1 max-w-min" />
                    </View>
                    <View className="mt-1 flex w-40 flex-row gap-2 bg-gray-100">
                        <Item className="shrink min-w-max" />
                        <Item className="shrink min-w-0" />
                    </View>
                </Section>
                <Section title="Flex columns and stretched heights">
                    <View className="flex h-24 flex-row gap-2 bg-gray-100">
                        <View className="flex h-24 w-28 flex-col gap-1 bg-gray-200">
                            <Item className="flex-1 max-h-fit" />
                            <Item className="flex-1" />
                        </View>
                        <Item className="w-24" />
                        <Item className="w-24 max-h-fit" />
                        <Item className="h-2 w-24 min-h-fit" />
                    </View>
                </Section>
                <Section title="Grid">
                    <View className="grid grid-cols-[auto_1fr_1fr] gap-2 bg-gray-100">
                        <Item className="min-w-max" />
                        <Item className="max-w-fit" />
                        <Item className="max-w-min max-h-fit" />
                    </View>
                </Section>
                <Section title="Tables">
                    <View className="bg-gray-100">
                        <Table className="max-w-fit border border-teal-600">
                            <Row>
                                <Cell className="px-1">max-w-fit</Cell>
                                <Cell className="px-1">second column</Cell>
                            </Row>
                        </Table>
                    </View>
                </Section>
                <Section title="Images: natural size, w-48 max-w-fit, w-4 min-w-min, h-8 w-48 max-w-max">
                    <View className="flex flex-row items-start gap-3">
                        <Image src={pattern} alt="Test pattern" />
                        <Image
                            src={pattern}
                            alt="Test pattern"
                            className="w-48 max-w-fit"
                        />
                        <Image
                            src={pattern}
                            alt="Test pattern"
                            className="w-4 min-w-min"
                        />
                        <Image
                            src={pattern}
                            alt="Test pattern"
                            className="h-8 w-48 max-w-max"
                        />
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
