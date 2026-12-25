// Gradients behind boxes: linear, radial and conic ones with their
// directions, shapes, stop positions and color spaces, next to borders and
// rounded corners, in tables and text, over a page break and behind a whole
// page. Those with transparent colors are a document of their own, because
// PDF/A-1 allows only the opaque ones.
import { Cell, Document, Page, Row, Table, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View className="mt-2">
            <Text role="h2" className="mb-1 text-[9pt] font-bold text-teal-800">
                {title}
            </Text>
            <View className="flex flex-row gap-2">{children}</View>
        </View>
    )
}

function Sample({ className }: { className: string }): PdfElement {
    return <View className={`h-10 flex-1 ${className}`} />
}

const linear = [
    'bg-linear-to-r from-sky-500 to-indigo-700',
    'bg-linear-to-tr from-yellow-300 via-red-500 to-purple-700',
    'bg-gradient-to-b from-emerald-400 from-10% via-white via-40% to-orange-500 to-90%',
    'bg-linear-65 from-purple-600 to-pink-400',
    'bg-linear-[45deg,#f00_20%,#ff0_20%,#ff0_80%,#00f_80%]',
]

const radial = [
    'bg-radial from-white to-slate-700',
    'bg-radial-[at_25%_25%] from-white to-zinc-900 to-75%',
    'bg-radial-[circle_closest-side] from-pink-400 from-40% to-fuchsia-700',
    'bg-radial-[10pt_at_bottom_right] from-amber-200 to-red-700',
]

const conic = [
    'bg-conic from-blue-600 to-lime-300',
    'bg-conic-180 from-indigo-600 via-indigo-50 to-indigo-600',
    'bg-conic-[from_45deg_at_30%_60%,#f00_25%,#0a0_25%,#0a0_50%,#00f_50%]',
    'rounded-full bg-conic/longer from-red-600 to-red-600',
]

const spaces = ['oklab', 'srgb', 'hsl', 'oklch', 'longer'] as const

function Entries(): PdfElement {
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '25mm', align: 'right' }]}
            cellClassName="px-1 py-0.5"
        >
            <Row
                header
                className="bg-linear-to-r from-teal-800 to-sky-500 text-white"
            >
                <Cell>Entry</Cell>
                <Cell>Share</Cell>
            </Row>
            <Row>
                <Cell>Consulting</Cell>
                <Cell className="bg-linear-to-l from-lime-300 from-60% to-lime-50 to-60%">
                    60 %
                </Cell>
            </Row>
        </Table>
    )
}

export function Gradients(): PdfElement {
    return (
        <Document title="Gradients" lang="en" tagged>
            <Page size="A5" className="p-[10mm] text-[8pt]">
                <Text role="h1" className="text-sm font-bold">
                    Gradients
                </Text>
                <Section title="Linear">
                    {linear.map((className) => (
                        <Sample className={className} />
                    ))}
                </Section>
                <Section title="Radial">
                    {radial.map((className) => (
                        <Sample className={className} />
                    ))}
                </Section>
                <Section title="Conic">
                    {conic.map((className) => (
                        <Sample className={className} />
                    ))}
                </Section>
                <Section title="Color spaces">
                    {spaces.map((space) => (
                        <View
                            className={`h-6 flex-1 bg-linear-to-r/${space} from-red-600 to-blue-600 p-1`}
                        >
                            <Text className="text-white">{space}</Text>
                        </View>
                    ))}
                </Section>
                <Section title="Borders and corners">
                    <Sample className="border-4 border-dashed border-teal-800 bg-linear-to-r from-sky-300 to-rose-500" />
                    <Sample className="rounded-tl-2xl rounded-br-2xl border border-black bg-linear-to-br from-sky-300 to-rose-500" />
                    <Sample className="rounded-full bg-amber-200 bg-radial from-lime-200 to-teal-700" />
                </Section>
                <Section title="Table and text">
                    <View className="flex-1">
                        <Entries />
                    </View>
                    <Text className="flex-1">
                        A{' '}
                        <Text className="bg-linear-to-r from-yellow-200 to-orange-400">
                            marked passage that continues with its gradient on
                            the next line
                        </Text>{' '}
                        of the text.
                    </Text>
                </Section>
                <View className="mt-3 rounded-xl border-2 border-teal-800 bg-linear-to-b from-teal-100 via-amber-100 to-rose-300 p-2">
                    {Array.from({ length: 14 }, (_, index) => (
                        <Text className="mb-1">
                            Line {index + 1} of a box over a page break
                        </Text>
                    ))}
                </View>
            </Page>
            <Page
                size="A5"
                className="bg-linear-to-br from-sky-100 to-indigo-300 p-[10mm] text-[8pt]"
            >
                <Text role="h2">A page with a gradient on the whole sheet</Text>
            </Page>
        </Document>
    )
}

const transparent = [
    'border-4 border-black/40 bg-linear-to-r from-sky-300 to-rose-500',
    'bg-amber-200 bg-linear-to-r from-blue-700 to-transparent',
    'bg-lime-100 bg-radial from-red-600/80 to-red-600/0',
    'bg-conic from-blue-700/20 to-blue-700',
    'rounded-xl bg-linear-to-r from-black to-white opacity-50',
]

export function TransparentGradients(): PdfElement {
    return (
        <Document title="Transparent gradients" lang="en" tagged>
            <Page
                size={{ width: 298, height: 128 }}
                className="p-[8mm] text-[8pt]"
            >
                <Text role="h1" className="text-sm font-bold">
                    Transparent gradients
                </Text>
                <View className="mt-2 flex flex-row gap-2">
                    {transparent.map((className) => (
                        <Sample className={className} />
                    ))}
                </View>
                <Text className="mt-3 text-base">
                    A{' '}
                    <Text className="bg-linear-to-r from-orange-500 to-orange-500/0">
                        fading mark
                    </Text>{' '}
                    in a line
                </Text>
            </Page>
        </Document>
    )
}
