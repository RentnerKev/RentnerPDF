// Images behind boxes: repeated and single ones, their sizes and places, all
// formats, corners, borders, tables, links, the header, the page, and a box
// that goes on on the next page. The second document has what is transparent:
// images with an alpha channel, faded and turned boxes.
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
import type { PdfElement } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'
import type { CorpusImagePath } from '../Types/corpus.types.ts'

const arrow = 'images/arrow.svg'
const dots = 'images/dots.svg'
const photo = 'images/photo.jpg'

function Sample({
    className,
    image = arrow,
}: {
    className: string
    image?: CorpusImagePath
}): PdfElement {
    return (
        <View>
            <View
                background={corpusImage(image)}
                className={`h-[24mm] ${className}`}
            />
            <Text className="mt-0.5 text-[6pt] text-gray-600">
                {`${image.slice('images/'.length)} ${className}`}
            </Text>
        </View>
    )
}

function Samples({
    title,
    image,
    classes,
}: {
    title: string
    image?: CorpusImagePath
    classes: readonly string[]
}): PdfElement {
    return (
        <View className="mb-3 break-inside-avoid">
            <Text role="h1" className="mb-1 text-[9pt] font-bold">
                {title}
            </Text>
            <View className="grid grid-cols-4 gap-2">
                {classes.map((className) => (
                    <Sample className={className} image={image} />
                ))}
            </View>
        </View>
    )
}

const items = Array.from({ length: 26 }, (_item, index) => ({
    name: `Article ${index + 1}`,
    price: 1250 + index * 199,
}))

export function BackgroundImages(): PdfElement {
    return (
        <Document title="Images behind boxes" lang="en" standard="pdf-ua-1">
            <Page
                background={corpusImage(dots)}
                className="bg-size-[5mm] p-[10mm] text-[8pt]"
            >
                <Header
                    background={corpusImage(arrow)}
                    className="h-[9mm] bg-size-[auto_100%] bg-right bg-no-repeat"
                >
                    <Text>The image of the header is on every page.</Text>
                </Header>
                <Samples
                    title="Repeated"
                    classes={[
                        'bg-repeat',
                        'bg-repeat-x',
                        'bg-repeat-y',
                        'bg-no-repeat',
                        'bg-repeat-space',
                        'bg-repeat-round',
                        'bg-repeat bg-center',
                        'bg-repeat-x bg-bottom-right',
                    ]}
                />
                <Samples
                    title="Sizes"
                    image={photo}
                    classes={[
                        'bg-cover',
                        'bg-cover bg-top',
                        'bg-contain bg-white',
                        'bg-contain bg-no-repeat bg-center bg-white',
                        'bg-size-[10mm]',
                        'bg-size-[50%_100%]',
                        'bg-size-[auto_33%] bg-repeat-y',
                        'bg-size-[3mm] bg-repeat-space bg-white',
                    ]}
                />
                <Samples
                    title="Places"
                    classes={[
                        'bg-no-repeat bg-top-left bg-white',
                        'bg-no-repeat bg-top bg-white',
                        'bg-no-repeat bg-right bg-white',
                        'bg-no-repeat bg-bottom-left bg-white',
                        'bg-no-repeat bg-position-[2mm_4mm] bg-white',
                        'bg-no-repeat bg-position-[25%_75%] bg-white',
                        'bg-no-repeat bg-position-[right_3mm_top_1mm] bg-white',
                        'bg-no-repeat bg-position-[-4mm_50%] bg-white',
                    ]}
                />
                <Samples
                    title="Corners and borders"
                    image={photo}
                    classes={[
                        'bg-cover rounded-xl',
                        'bg-cover rounded-full',
                        'bg-size-[6mm] rounded-tl-[12mm] rounded-br-[12mm]',
                        'bg-cover border-4 border-double border-sky-800',
                        'bg-no-repeat border-[3mm] border-dashed border-amber-600',
                        'bg-size-[8mm] border-l-[4mm] border-emerald-600',
                        'bg-cover shadow-[2mm_2mm_0_#64748b]',
                        'bg-cover outline-2 outline-offset-2 outline-rose-600',
                    ]}
                />
                <View className="mb-3 grid grid-cols-4 gap-2">
                    <Sample image="images/rgb.png" className="bg-size-[6mm]" />
                    <Sample
                        image="images/lossless.webp"
                        className="bg-size-[6mm]"
                    />
                    <Sample
                        image="images/frames.gif"
                        className="bg-size-[6mm]"
                    />
                    <Sample
                        image="images/chart.svg"
                        className="bg-size-[100%_100%]"
                    />
                </View>
                <Table className="mb-3 w-full" cellClassName="px-2 py-1">
                    <Row
                        header
                        background={corpusImage(arrow)}
                        className="bg-size-[12mm_9mm] font-bold"
                    >
                        <Cell>Row with an image</Cell>
                        <Cell>that goes on</Cell>
                        <Cell>through its cells</Cell>
                    </Row>
                    <Row className="bg-white">
                        <Cell>One</Cell>
                        <Cell
                            background={corpusImage(photo)}
                            className="bg-cover bg-center text-white"
                        >
                            Cell with an image
                        </Cell>
                        <Cell>Three</Cell>
                    </Row>
                </Table>
                <Link
                    href="https://example.com"
                    background={corpusImage(arrow)}
                    className="mb-3 bg-white bg-no-repeat bg-right p-2 pr-[15mm]"
                >
                    <Text>A link with its arrow</Text>
                </Link>
                <View
                    background={corpusImage(arrow)}
                    className="mb-3 bg-size-[9mm] bg-repeat-y bg-white pl-[12mm]"
                >
                    <Text className="mb-1 font-bold">
                        The images go on after the page break.
                    </Text>
                    <View role="list">
                        {items.map(({ name }) => (
                            <Text role="listitem" className="py-1.5">
                                {name}
                            </Text>
                        ))}
                    </View>
                </View>
                <Table
                    className="w-full"
                    cellClassName="px-2 py-1"
                    data={items}
                    columns={[
                        { key: 'name', header: 'Article' },
                        {
                            key: 'price',
                            header: 'Price',
                            align: 'end',
                            format: { minorUnits: 2, suffix: ' €' },
                        },
                    ]}
                >
                    <Row
                        before={2}
                        background={corpusImage(dots)}
                        className="bg-sky-100"
                    >
                        <Cell colSpan={2}>A row between the articles</Cell>
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}

export function TransparentBackgrounds(): PdfElement {
    return (
        <Document title="Transparent images behind boxes" lang="en">
            <Page size="A5" className="p-[10mm] text-[8pt]">
                <Samples
                    title="Alpha channel"
                    image="images/rgba.png"
                    classes={[
                        'bg-size-[8mm] bg-amber-200',
                        'bg-cover bg-linear-to-r from-sky-300 to-rose-300',
                        'bg-size-[7mm] bg-repeat-space bg-slate-800',
                        'bg-size-[7mm] border-[2mm] border-black/40',
                    ]}
                />
                <Samples
                    title="Faded, turned and mirrored"
                    classes={[
                        'opacity-40',
                        'bg-repeat-space rotate-6',
                        '-scale-x-100 bg-no-repeat bg-white',
                        'skew-x-6 rounded-xl opacity-60',
                    ]}
                />
                <Samples
                    title="Faded, turned and mirrored photos"
                    image="images/photo.jpg"
                    classes={[
                        'opacity-40 bg-cover',
                        'bg-size-[5mm] rotate-6',
                        '-scale-x-100 bg-cover',
                        'bg-size-[9mm] skew-x-6 rounded-xl opacity-60',
                    ]}
                />
            </Page>
        </Document>
    )
}
