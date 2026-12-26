// Lines at texts: every style under, over and through a text with the
// thickness of the font and with thicker ones, distances from the text,
// thickness and distance in proportion to the text, markers behind words,
// lines in nested and wrapping text, over text of several sizes, in justified
// and right-to-left text, a cut line, links and a table.
import {
    Cell,
    Document,
    Link,
    Page,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const styles = ['solid', 'double', 'dotted', 'dashed', 'wavy'] as const
const styleClasses = {
    solid: 'decoration-solid',
    double: 'decoration-double',
    dotted: 'decoration-dotted',
    dashed: 'decoration-dashed',
    wavy: 'decoration-wavy',
} as const

const hebrew = 'הסכם זה נערך בין הצדדים ביום 14.03.2026 וכולל את כל התנאים.'

const terms =
    'The parties agree on the delivery of the goods by the end of the month. A delay has to be announced in writing, with the reason and a new date.'

function Heading({ children }: { children: string }): PdfElement {
    return (
        <Text role="h2" className="mt-4 mb-1.5 font-bold keep-with-next">
            {children}
        </Text>
    )
}

function StyleRow({ label, classes }: { label: string; classes: string }) {
    return (
        <View className="flex gap-3 py-1">
            <Text className="w-[62pt] text-gray-600">{label}</Text>
            {styles.map((style) => (
                <Text
                    key={style}
                    className={`flex-1 decoration-rose-600 ${classes} ${styleClasses[style]}`}
                >
                    Haxgypj
                </Text>
            ))}
        </View>
    )
}

function Styles(): PdfElement {
    return (
        <View className="text-[9pt]">
            <StyleRow label="underline" classes="underline" />
            <StyleRow label="overline" classes="overline" />
            <StyleRow label="line-through" classes="line-through" />
            <StyleRow label="2, under" classes="underline decoration-2" />
            <StyleRow label="2, over" classes="overline decoration-2" />
            <StyleRow label="2, through" classes="line-through decoration-2" />
            <StyleRow
                label="4, offset 4"
                classes="underline decoration-4 underline-offset-4"
            />
        </View>
    )
}

function Distances(): PdfElement {
    return (
        <View className="grid grid-cols-3 gap-x-4 gap-y-2 text-[9pt]">
            <Text className="underline underline-offset-1">Offset of 1 px</Text>
            <Text className="underline underline-offset-8">Offset of 8 px</Text>
            <Text className="underline underline-offset-[3pt]">
                Offset of 3 pt
            </Text>
            <Text className="underline decoration-sky-300 decoration-[0.5em] -underline-offset-4">
                A marker behind it
            </Text>
            <Text className="underline decoration-[10%] underline-offset-[25%]">
                In proportion
            </Text>
            <Text className="underline decoration-0">As thin as it gets</Text>
            <Text className="underline decoration-from-font underline-offset-auto">
                As in the font
            </Text>
            <Text className="line-through decoration-rose-600 decoration-[1.5pt]">
                Crossed out
            </Text>
            <Text className="overline decoration-double decoration-teal-600">
                Two lines above
            </Text>
        </View>
    )
}

function Nested(): PdfElement {
    return (
        <View className="space-y-2">
            <Text>
                {'The total of '}
                <Text className="underline decoration-double decoration-gray-700">
                    1,284.00 €
                </Text>
                {' replaces '}
                <Text className="line-through decoration-rose-600 decoration-2">
                    1,390.00 €
                </Text>
                {', and the '}
                <Text className="underline decoration-wavy decoration-rose-600">
                    recieved
                </Text>
                {' amount is '}
                <Text className="font-bold underline decoration-amber-300 decoration-[6pt] -underline-offset-2">
                    credited
                </Text>
                {'.'}
            </Text>
            <Text className="underline decoration-dashed decoration-teal-600 underline-offset-4">
                {'One line runs under '}
                <Text className="font-bold text-teal-600">bold</Text>
                {' and '}
                <Text className="text-[13pt]">larger</Text>
                {' words, '}
                <Text className="no-underline">even if they ask for none</Text>
                {', and '}
                <Text className="line-through decoration-solid decoration-rose-600">
                    another one through them
                </Text>
                {'.'}
            </Text>
            <Text>
                {'More in the '}
                <Link
                    href="https://example.com/terms"
                    className="text-sky-600 underline decoration-dotted decoration-2 underline-offset-2"
                >
                    terms and conditions of the delivery, which this link wraps
                    onto a second line to show
                </Link>
                {'.'}
            </Text>
        </View>
    )
}

function Wrapping(): PdfElement {
    return (
        <View className="grid grid-cols-2 gap-4">
            <Text className="underline decoration-wavy decoration-sky-600">
                {terms}
            </Text>
            <Text className="text-justify underline decoration-dotted decoration-2 decoration-teal-600">
                {terms}
            </Text>
            <View dir="rtl">
                <Text
                    lang="he"
                    className="underline decoration-dashed decoration-2 decoration-rose-600 underline-offset-4"
                >
                    {hebrew}
                </Text>
            </View>
            <View dir="rtl">
                <Text lang="he">
                    {'הסכם זה '}
                    <Text className="underline decoration-wavy decoration-rose-600">
                        נערך בין הצדדים
                    </Text>
                    {' ביום '}
                    <Text className="overline decoration-double">
                        14.03.2026
                    </Text>
                </Text>
            </View>
            <Text className="truncate underline decoration-double">
                {terms}
            </Text>
            <Text className="text-center underline decoration-4 decoration-amber-300">
                {'Lines in the middle\nof two lengths'}
            </Text>
        </View>
    )
}

function Sums(): PdfElement {
    return (
        <Table
            columns={[{ width: '1fr' }, { width: '30mm', align: 'right' }]}
            cellClassName="px-2 py-1"
        >
            <Row>
                <Cell>Goods</Cell>
                <Cell>1,150.00</Cell>
            </Row>
            <Row>
                <Cell>Freight</Cell>
                <Cell className="underline underline-offset-4">134.00</Cell>
            </Row>
            <Row footer className="font-bold">
                <Cell>Total</Cell>
                <Cell className="underline decoration-double underline-offset-4">
                    1,284.00
                </Cell>
            </Row>
        </Table>
    )
}

export function TextDecorations(): PdfElement {
    return (
        <Document title="Lines at texts" lang="en" tagged>
            <Page
                size={{ width: 420, height: 760 }}
                className="p-[10mm] text-[8pt]"
            >
                <Text
                    role="h1"
                    className="text-sm font-bold underline decoration-sky-600 decoration-2 underline-offset-4"
                >
                    Lines at texts
                </Text>
                <Heading>Styles</Heading>
                <Styles />
                <Heading>Thickness and distance</Heading>
                <Distances />
                <Heading>Nested text</Heading>
                <Nested />
                <Heading>Several lines</Heading>
                <Wrapping />
                <Heading>Sums</Heading>
                <Sums />
            </Page>
        </Document>
    )
}
