// Labels in texts: padding, borders, margins, rounded corners, rings and
// gradients of spans. Labels over lines and pages, in each other, in links,
// lists and tables, next to larger and smaller text, with letter spacing,
// justified, cut off, from right to left and in a header.
import {
    Cell,
    Document,
    Header,
    Link,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const colors = {
    green: 'bg-green-100 text-green-800',
    amber: 'border border-amber-400 bg-amber-100 text-amber-900',
    red: 'bg-red-600 text-white',
}

function Label({
    color,
    children,
}: {
    color: keyof typeof colors
    children?: PdfNode
}): PdfElement {
    return (
        <Text
            className={`rounded-full px-1.5 py-px text-[7pt] font-bold ${colors[color]}`}
        >
            {children}
        </Text>
    )
}

function Key({ children }: { children?: PdfNode }): PdfElement {
    return (
        <Text
            role="code"
            className="mx-px rounded-sm border border-b-2 border-slate-400 bg-white px-1 text-[8pt] shadow-[0_1px_0_#cbd5e1]"
        >
            {children}
        </Text>
    )
}

const terms =
    'a part of the text that goes on over several lines, so that its box is open where a line ends'

export function Labels(): PdfElement {
    return (
        <Document title="Labels" lang="en" tagged>
            <Page
                size={{ width: 298, height: 420 }}
                className="p-[10mm] text-[9pt] leading-relaxed"
            >
                <Header>
                    <Text className="text-right text-[7pt]">
                        Page{' '}
                        <Text className="rounded border border-slate-300 px-1">
                            <PageNumber />
                        </Text>
                    </Text>
                </Header>
                <Text role="h1" className="text-base font-bold">
                    Orders <Label color="red">3 open</Label>
                </Text>
                <Text className="mt-2">
                    Order 1042 is <Label color="green">Paid</Label>, order 1043{' '}
                    <Label color="amber">Partly delivered</Label> and order 1044{' '}
                    <Label color="red">Overdue</Label>. Press <Key>Ctrl</Key> +{' '}
                    <Key>P</Key> to print them, or run{' '}
                    <Text
                        role="code"
                        className="rounded bg-slate-100 px-1 py-0.5 text-[8pt] text-rose-800"
                    >
                        orders --print
                    </Text>
                    .
                </Text>
                <Text className="mt-3">
                    With a border:{' '}
                    <Text className="rounded-lg border-2 border-dashed border-sky-600 px-2">
                        {terms}
                    </Text>
                    , and then the text after it.
                </Text>
                <Text className="mt-3 text-justify">
                    Justified, with one gradient:{' '}
                    <Text className="rounded-md bg-linear-to-r from-indigo-200 to-pink-200 px-1.5 py-0.5">
                        {terms}
                    </Text>
                    , and then the text after it.
                </Text>
                <Text className="mt-3">
                    In each other:{' '}
                    <Text className="mx-1 rounded-lg bg-slate-200 px-2 py-1">
                        outside{' '}
                        <Text className="rounded bg-white px-1 ring-1 ring-slate-400">
                            inside{' '}
                            <Text className="border-l-4 border-l-red-600 pl-1">
                                and a side
                            </Text>
                        </Text>
                    </Text>
                    , <Text className="px-2 underline">underlined</Text>,{' '}
                    <Text className="-ml-1 bg-lime-200 pr-3 text-[13pt] tracking-widest">
                        wide
                    </Text>{' '}
                    and <Text className="bg-yellow-200">only marked</Text>.
                </Text>
                <Text className="mt-3">
                    A link:{' '}
                    <Link
                        href="https://example.com/orders"
                        className="rounded bg-blue-700 px-2 py-1 text-white"
                    >
                        Open the orders
                    </Link>
                </Text>
                <Text className="mt-3 w-[45mm] truncate">
                    Cut off:{' '}
                    <Text className="rounded-md bg-rose-200 px-1.5">
                        a label that is too long for its line
                    </Text>
                </Text>
                <Text dir="rtl" className="mt-3">
                    {'הזמנה '}
                    <Text className="rounded-full border-l-4 border-sky-600 bg-sky-200 pr-1 pl-3">
                        שולמה
                    </Text>
                    {' 1042 '}
                    <Text className="rounded bg-lime-200 px-2">Order 7</Text>
                </Text>
                <Text className="mt-3">
                    Over a page break:{' '}
                    <Text className="rounded-md border border-emerald-600 bg-emerald-50 px-1.5">
                        {`${terms}. `.repeat(4)}
                    </Text>
                </Text>
                <View role="list" className="mt-3 list-disc pl-4">
                    <Text role="listitem">
                        <Label color="green">New</Label> The first item
                    </Text>
                    <Text role="listitem">
                        <Label color="amber">Changed</Label> The second item,
                        whose text is so long that it goes on on the next line
                    </Text>
                </View>
                <Table className="mt-3">
                    <Row className="border-b">
                        <Cell className="py-1">Coffee</Cell>
                        <Cell className="py-1">
                            <Text className="text-right">
                                <Label color="green">In stock</Label>
                            </Text>
                        </Cell>
                    </Row>
                    <Row>
                        <Cell className="py-1">Tea</Cell>
                        <Cell className="py-1">
                            <Text className="text-right">
                                <Label color="red">Sold out</Label>
                            </Text>
                        </Cell>
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}
