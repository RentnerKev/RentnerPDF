// Shadows and rings: every size of Tailwind, colors, opacities and arbitrary
// ones, around and inside of square, round and transparent boxes, with
// borders, gradients, opacity, transforms and clips, on text, images, cells
// and links, many equal ones, one over a page break and one at the page's edge.
import {
    Cell,
    Document,
    Image,
    Link,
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
        <View className="mt-2">
            <Text role="h2" className="mb-2 text-[9pt] font-bold text-teal-800">
                {title}
            </Text>
            <View className="flex flex-row flex-wrap gap-x-5 gap-y-4 px-2">
                {children}
            </View>
        </View>
    )
}

/** A box with a label, which is its class name by default. */
function Sample({
    className,
    box = 'rounded-md bg-white',
    label = className,
}: {
    className: string
    box?: string
    label?: string
}): PdfElement {
    return (
        <View className={`h-9 w-14 p-1 text-[6pt] ${box} ${className}`}>
            <Text>{label}</Text>
        </View>
    )
}

export function Shadows(): PdfElement {
    return (
        <Document title="Shadows and rings" lang="en" tagged>
            <Page size="A5" className="p-[10mm] text-[8pt]">
                <Text role="h1" className="text-sm font-bold">
                    Shadows and rings
                </Text>
                <Section title="Sizes">
                    <Sample className="shadow-2xs" />
                    <Sample className="shadow-xs" />
                    <Sample className="shadow-sm" />
                    <Sample className="shadow-md" />
                    <Sample className="shadow-lg" />
                    <Sample className="shadow-xl" />
                    <Sample className="shadow-2xl" />
                    <Sample className="inset-shadow-2xs" box="bg-sky-100" />
                    <Sample className="inset-shadow-xs" box="bg-sky-100" />
                    <Sample className="inset-shadow-sm" box="bg-sky-100" />
                </Section>
                <Section title="Colors, opacities and arbitrary shadows">
                    <Sample
                        label="sky/50"
                        className="shadow-lg shadow-sky-500/50"
                    />
                    <Sample className="shadow-md/40" />
                    <Sample
                        label="arbitrary"
                        className="shadow-[0_2px_8px_rgb(0_0_0/0.2)]"
                    />
                    <Sample
                        label="two"
                        className="shadow-[4px_4px_#f59e0b,-4px_-4px_6px_-1px_#7c3aed]"
                    />
                    <Sample
                        label="inset"
                        className="inset-shadow-[4px_2px_6px_2px_#be123c]"
                        box="rounded-xl bg-rose-100"
                    />
                    <Sample
                        label="no fill"
                        className="shadow-[0_0_10px_4px_#0f766e]"
                        box="rounded-full border border-teal-800"
                    />
                    <Sample
                        label="sharp"
                        className="shadow-[3px_3px_#334155]"
                        box="rounded-lg"
                    />
                    <Sample
                        label="uneven"
                        className="shadow-xl shadow-red-600"
                        box="rounded-t-2xl rounded-br-[20px] bg-linear-to-r from-red-100 to-amber-200"
                    />
                    <Sample
                        label="sharp inset"
                        className="inset-shadow-[3px_-3px_#0369a1]"
                        box="rounded-lg border-2 border-dashed border-sky-900 bg-sky-100"
                    />
                    <Sample
                        label="large blur"
                        className="shadow-[0_0_24px_#000]"
                        box="h-4 bg-white"
                    />
                </Section>
                <Section title="Rings">
                    <Sample className="ring" />
                    <Sample label="blue" className="ring-2 ring-blue-600" />
                    <Sample
                        label="rose/40"
                        className="ring-4 ring-rose-500/40"
                        box="bg-white"
                    />
                    <Sample
                        label="inset-ring-2"
                        className="inset-ring-2 inset-ring-amber-500"
                    />
                    <Sample
                        label="offset"
                        className="ring-2 ring-offset-2 ring-violet-600 ring-offset-violet-100"
                        box="rounded-lg bg-violet-600 text-white"
                    />
                    <Sample
                        label="ring-inset"
                        className="ring-3 ring-inset ring-emerald-600"
                        box="rounded-full bg-emerald-50"
                    />
                    <Sample
                        label="all of them"
                        className="ring-1 shadow-lg inset-ring-1 inset-shadow-sm inset-ring-white/60 ring-black/20"
                        box="rounded-lg bg-sky-500 text-white"
                    />
                </Section>
                <Section title="Transforms, opacity, clips and content">
                    <Sample label="rotate-12" className="rotate-12 shadow-lg" />
                    <Sample
                        label="skewed"
                        className="scale-x-75 -skew-x-12 shadow-[4px_4px_6px_#000]"
                        box="bg-amber-200"
                    />
                    <Sample
                        label="opacity-50"
                        className="opacity-50 shadow-md shadow-black"
                        box="bg-lime-300"
                    />
                    <View className="h-9 w-14 overflow-hidden bg-gray-100 p-3">
                        <Sample className="shadow-lg" />
                    </View>
                    <Image
                        src={corpusImage('images/photo.jpg')}
                        alt="A photo with a shadow"
                        className="h-9 w-14 rounded-lg shadow-lg ring-1 ring-black/10"
                    />
                </Section>
                <View className="mt-4 flex flex-row items-start gap-5 px-2">
                    <Text className="rounded-sm bg-yellow-100 px-2 py-1 shadow-sm">
                        A <Text className="font-bold">paragraph</Text> with a
                        shadow
                    </Text>
                    <Link
                        href="https://example.com/"
                        className="rounded-full bg-teal-700 px-3 py-1 shadow-md"
                    >
                        <Text className="text-white">A button</Text>
                    </Link>
                    <Table
                        columns={[{ width: '20mm' }, { width: '15mm' }]}
                        cellClassName="px-1 py-0.5 inset-ring-1 inset-ring-gray-300"
                        className="rounded-sm shadow-md"
                    >
                        <Row>
                            <Cell>Consulting</Cell>
                            <Cell>120.00</Cell>
                        </Row>
                        <Row>
                            <Cell>Travel</Cell>
                            <Cell className="bg-rose-100 inset-shadow-xs">
                                45.00
                            </Cell>
                        </Row>
                    </Table>
                </View>
                <View className="mt-5 rounded-xl border border-gray-300 bg-white p-2 shadow-lg ring-2 inset-shadow-[0_0_8px_#0ea5e9] ring-orange-400">
                    {Array.from({ length: 10 }, (_, index) => (
                        <Text className="mb-1">
                            Line {index + 1} of a box over a page break
                        </Text>
                    ))}
                </View>
                <View className="mt-5 flex flex-row flex-wrap gap-3">
                    {Array.from({ length: 24 }, (_, index) => (
                        <View className="w-[25mm] rounded-lg bg-white p-1 shadow-sm">
                            <Text>Card {index + 1}</Text>
                        </View>
                    ))}
                </View>
                <View className="absolute right-0 bottom-0 h-20 w-20 rounded-tl-3xl bg-indigo-100 shadow-2xl shadow-indigo-900" />
            </Page>
        </Document>
    )
}
