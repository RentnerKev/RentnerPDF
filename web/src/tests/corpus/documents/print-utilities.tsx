// Print utilities that paint more than plain boxes: rounded corners on
// backgrounds, borders, clips and images; dashed, dotted and double borders;
// `overflow-hidden` clipping a box, an absolutely positioned child and a box
// split across pages; underline, overline and line-through with their
// propagation; numeric font variants; CSS `transform` in SVG markup next to
// the `transform` attribute.
import { Document, Image, Page, Svg, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const borders = [
    'rounded-lg bg-teal-100',
    'rounded-xl border-2 border-teal-700',
    'rounded-tl-2xl rounded-br-2xl border border-gray-500',
    'rounded-lg border-4 border-t-red-600 border-r-green-600 border-b-blue-600 border-l-amber-500',
    'border-2 border-dashed border-orange-600',
    'rounded-lg border-2 border-dotted border-sky-700',
    'border-4 border-double border-gray-800',
    'rounded-full border-2 border-dashed border-fuchsia-600',
] as const

const amounts = ['1,111.11', '8,808.08', '10,000.00', '0.10'] as const

const numerals = ['proportional-nums', 'tabular-nums'] as const

const paragraph =
    'A box with overflow-hidden keeps clipping when it continues on the next page: each part is clipped to its own padding box, and the rounded corners belong to the first and the last part only.'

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
                className="border-b border-gray-300 pb-0.5 text-[7pt] font-bold tracking-widest text-gray-500 uppercase"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

export function PrintUtilities(): PdfElement {
    return (
        <Document title="Print utilities" lang="en">
            <Page size="A5" className="p-[12mm] text-[8pt] text-gray-900">
                <Text role="h1" className="text-lg font-bold">
                    Print utilities
                </Text>
                <Section title="Rounded corners and border styles">
                    <View className="grid grid-cols-4 gap-2">
                        {borders.map((border) => (
                            <View
                                key={border}
                                className={`flex h-12 items-center justify-center p-1 ${border}`}
                            >
                                <Text className="text-center text-[5pt] text-gray-600">
                                    {border}
                                </Text>
                            </View>
                        ))}
                    </View>
                </Section>
                <Section title="Overflow">
                    <View className="flex flex-row items-start gap-3">
                        <View className="h-12 w-36 overflow-hidden rounded-lg border border-gray-400 bg-gray-50 p-1.5">
                            <Text className="text-[7pt]">
                                This text is longer than its box. Lines below
                                the padding box are clipped, and so are the
                                parts outside the rounded corners of the box.
                            </Text>
                        </View>
                        <Image
                            src={corpusImage('images/photo.jpg')}
                            alt="Photo clipped to a circle"
                            className="size-12 rounded-full object-cover"
                        />
                        <View className="relative size-12 overflow-hidden rounded-xl bg-teal-700">
                            <View className="absolute -top-3 -right-3 size-9 rounded-full bg-amber-400" />
                            <Text className="absolute bottom-1 left-1 text-[6pt] text-white">
                                absolute
                            </Text>
                        </View>
                    </View>
                </Section>
                <Section title="Text decoration">
                    <View className="flex flex-row gap-4">
                        <View className="flex w-40 flex-col gap-1">
                            <Text className="underline">
                                Underlined text that wraps: every line gets its
                                own underline, as wide as the line.
                            </Text>
                            <Text className="text-gray-500 line-through">
                                Struck through: 129.00 €
                            </Text>
                            <Text className="overline">Overline</Text>
                            <Text className="underline decoration-red-600">
                                A red underline on dark text
                            </Text>
                        </View>
                        <View className="flex flex-1 flex-col gap-1">
                            <View className="underline decoration-teal-700">
                                <Text>A box underlines its texts;</Text>
                                <Text className="font-bold no-underline">
                                    no-underline cannot remove it.
                                </Text>
                            </View>
                            <View className="relative h-8 underline">
                                <Text>In-flow text is underlined,</Text>
                                <Text className="absolute right-0 bottom-0">
                                    an absolute box is not.
                                </Text>
                            </View>
                        </View>
                    </View>
                </Section>
                <Section title="Numeric variants">
                    <View className="flex flex-row gap-6">
                        {numerals.map((numeral) => (
                            <View
                                key={numeral}
                                className="flex flex-col items-end"
                            >
                                <Text className="text-[6pt] text-gray-500">
                                    {numeral}
                                </Text>
                                {amounts.map((amount) => (
                                    <Text key={amount} className={numeral}>
                                        {amount}
                                    </Text>
                                ))}
                            </View>
                        ))}
                        <View className="flex flex-col">
                            <Text className="slashed-zero">
                                slashed-zero: 1000
                            </Text>
                            <Text className="diagonal-fractions">
                                diagonal-fractions: 1/2 3/4
                            </Text>
                            <Text className="oldstyle-nums">
                                oldstyle-nums: 1234567890
                            </Text>
                            <Text className="slashed-zero tabular-nums">
                                combined: 1000.10
                            </Text>
                        </View>
                    </View>
                </Section>
                <Section title="SVG transform">
                    <Svg
                        src={corpusImage('images/transforms.svg')}
                        alt="Three squares: turned by the attribute, by a CSS rule and by a style attribute"
                        className="w-[75mm]"
                    />
                    <View className="flex w-[75mm] flex-row justify-around text-[6pt] text-gray-600">
                        <Text>attribute</Text>
                        <Text>CSS rule wins</Text>
                        <Text>style wins</Text>
                    </View>
                </Section>
                <Section title="Clip across a page break">
                    <View className="flex flex-col gap-2 overflow-hidden rounded-xl border-2 border-dashed border-teal-700 bg-teal-50 p-3">
                        {[1, 2, 3, 4, 5, 6, 7, 8].map((index) => (
                            <View key={index} className="flex flex-col gap-1">
                                <View className="-mx-6 h-1.5 bg-teal-600" />
                                <Text>
                                    {index}. {paragraph}
                                </Text>
                            </View>
                        ))}
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
