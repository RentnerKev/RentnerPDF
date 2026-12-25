// Graphics on stationery: a letterhead PDF behind the page, SVGs as vectors
// (a chart with a gradient, `<use>` and a text label; a seal fitted by its
// `preserveAspectRatio` and by `object-*` classes) and raster images with
// every `object-fit` mode and keyword positions, PNG alpha over a colored
// box, the first frame of a GIF and a WebP.
import { Document, Image, Page, Svg, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const fits = [
    'object-fill',
    'object-contain',
    'object-cover',
    'object-none',
    'object-scale-down',
] as const

const positions = [
    'object-top-left',
    'object-top',
    'object-top-right',
    'object-left',
    'object-center',
    'object-right',
    'object-bottom-left',
    'object-bottom',
    'object-bottom-right',
] as const

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="section" className="mt-4 flex flex-col gap-2">
            <Text role="h2" className="text-sm font-bold text-teal-800">
                {title}
            </Text>
            {children}
        </View>
    )
}

function Tile({
    caption,
    children,
}: {
    caption: string
    children?: PdfNode
}): PdfElement {
    return (
        <View
            role="figure"
            alt={`Test image: ${caption}`}
            className="flex flex-col items-center gap-1"
        >
            {children}
            <Text className="text-[7pt] text-gray-600">{caption}</Text>
        </View>
    )
}

export function Graphics(): PdfElement {
    const pattern = corpusImage('images/rgb.png')
    const seal = corpusImage('images/seal.svg')
    return (
        <Document title="Graphics on stationery" lang="en">
            <Page
                size="A4"
                className="px-[25mm] pt-[45mm] pb-[25mm]"
                letterhead={{ src: corpusImage('pdf/letterhead.pdf') }}
            >
                <Text role="h1" className="text-lg font-bold">
                    Graphics on stationery
                </Text>
                <Section title="SVG chart">
                    <Svg
                        src={corpusImage('images/chart.svg')}
                        alt="Quarterly revenue chart"
                        className="w-[120mm]"
                    />
                </Section>
                <Section title="SVG in boxes of another shape">
                    <View className="flex flex-row gap-4">
                        <Tile caption="preserveAspectRatio">
                            <Svg src={seal} className="h-16 w-32 bg-gray-100" />
                        </Tile>
                        <Tile caption="object-left">
                            <Svg
                                src={seal}
                                className="h-16 w-32 bg-gray-100 object-contain object-left"
                            />
                        </Tile>
                        <Tile caption="object-cover object-top">
                            <Svg
                                src={seal}
                                className="h-16 w-32 bg-gray-100 object-cover object-top"
                            />
                        </Tile>
                        <Tile caption="object-fill">
                            <Svg
                                src={seal}
                                className="h-16 w-32 bg-gray-100 object-fill"
                            />
                        </Tile>
                    </View>
                </Section>
                <Section title="object-fit">
                    <View className="flex flex-row gap-3">
                        {fits.map((fit) => (
                            <Tile key={fit} caption={fit}>
                                <Image
                                    src={pattern}
                                    className={`size-14 border border-gray-300 bg-gray-50 ${fit}`}
                                />
                            </Tile>
                        ))}
                    </View>
                </Section>
                <Section title="object-position with object-none">
                    <View className="grid grid-cols-9 gap-1.5">
                        {positions.map((position) => (
                            <Tile
                                key={position}
                                caption={position.replace('object-', '')}
                            >
                                <Image
                                    src={pattern}
                                    className={`h-9 w-12 border border-gray-300 object-none ${position}`}
                                />
                            </Tile>
                        ))}
                    </View>
                </Section>
                <Section title="Alpha, GIF and WebP">
                    <View className="flex flex-row items-end gap-4">
                        <Tile caption="PNG alpha on amber">
                            <View className="bg-amber-300 p-2">
                                <Image
                                    src={corpusImage('images/rgba.png')}
                                    className="w-16"
                                />
                            </View>
                        </Tile>
                        <Tile caption="GIF, first frame">
                            <Image
                                src={corpusImage('images/frames.gif')}
                                className="w-16"
                            />
                        </Tile>
                        <Tile caption="WebP">
                            <Image
                                src={corpusImage('images/lossless.webp')}
                                className="w-24"
                            />
                        </Tile>
                        <Tile caption="JPEG, object-cover">
                            <Image
                                src={corpusImage('images/photo.jpg')}
                                className="h-16 w-28 object-cover"
                            />
                        </Tile>
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
