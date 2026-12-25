// An accessible report as PDF/UA-1: headings, paragraphs, a list with
// labels, a figure with alt text, a decorative image, a quote in another
// language, a table with column and row headers that repeats its header
// row on the next page, links, and a header and footer that are artifacts.
import {
    Cell,
    Document,
    Image,
    Link,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const regions = ['North', 'East', 'South', 'West'] as const

/** Deterministic monthly figures in euros. */
const months = Array.from({ length: 24 }, (_, index) => ({
    month: `Month ${index + 1}`,
    north: 1200 + ((index * 37) % 400),
    east: 900 + ((index * 53) % 350),
    south: 1500 + ((index * 29) % 500),
    west: 700 + ((index * 41) % 300),
}))

function euros(value: number): string {
    return `${value} €`
}

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="section" className="mt-5 flex flex-col gap-2">
            <Text role="h2" className="text-base font-bold text-teal-800">
                {title}
            </Text>
            {children}
        </View>
    )
}

function Item({
    label,
    children,
}: {
    label: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="listitem" className="flex flex-row gap-2">
            <Text role="label" className="w-4 text-teal-700">
                {label}
            </Text>
            <Text className="flex-1">{children}</Text>
        </View>
    )
}

export function Accessibility(): PdfElement {
    return (
        <Document
            title="Accessible annual report"
            lang="en"
            standard="pdf-ua-1"
        >
            <Page
                size="A4"
                className="p-page text-sm"
                header={
                    <View className="mb-4 flex flex-row items-center justify-between border-b border-gray-300 pb-1">
                        <Text className="text-xs text-gray-500">
                            Annual report 2026
                        </Text>
                        <Image
                            src={corpusImage('images/rgb.png')}
                            alt=""
                            className="h-3"
                        />
                    </View>
                }
                footer={
                    <Text className="mt-4 text-center text-xs text-gray-500">
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                }
            >
                <Text role="h1" className="text-2xl font-bold">
                    Accessible annual report
                </Text>
                <Text className="mt-2 text-gray-700">
                    This report is a tagged PDF: screen readers follow its
                    headings, lists and tables in reading order, and the running
                    header and the page numbers are left out as artifacts.
                </Text>
                <Section title="Highlights">
                    <View role="list" className="flex flex-col gap-1">
                        <Item label="1.">Revenue grew in every region.</Item>
                        <Item label="2.">
                            The southern region opened two new sites.
                        </Item>
                        <Item label="3.">
                            Customer satisfaction reached its highest value.
                        </Item>
                    </View>
                </Section>
                <Section title="Revenue by quarter">
                    <View className="flex flex-row items-start gap-4">
                        <Svg
                            src={corpusImage('images/chart.svg')}
                            alt="Bar chart: revenue rose in each of the four quarters"
                            className="w-[80mm]"
                        />
                        <View className="flex-1">
                            <Text
                                role="caption"
                                className="text-xs text-gray-600"
                            >
                                Figure 1: revenue per quarter.
                            </Text>
                            <Text
                                role="blockquote"
                                lang="de-DE"
                                className="mt-2 italic"
                            >
                                „Ein gutes Jahr für alle Regionen.“
                            </Text>
                        </View>
                    </View>
                </Section>
                <Section title="Monthly revenue by region">
                    <Table
                        columns={[
                            { width: '1fr' },
                            ...regions.map(() => ({
                                width: '22mm',
                                align: 'right' as const,
                            })),
                        ]}
                        cellClassName="px-1 py-0.5"
                        className="text-xs"
                    >
                        <Row
                            header
                            className="border-b border-gray-400 font-bold"
                        >
                            <Cell>Month</Cell>
                            {regions.map((region) => (
                                <Cell key={region}>{region}</Cell>
                            ))}
                        </Row>
                        {months.map((row) => (
                            <Row key={row.month} className="even:bg-gray-50">
                                <Cell
                                    role="th"
                                    scope="row"
                                    className="font-semibold"
                                >
                                    {row.month}
                                </Cell>
                                <Cell>{euros(row.north)}</Cell>
                                <Cell>{euros(row.east)}</Cell>
                                <Cell>{euros(row.south)}</Cell>
                                <Cell>{euros(row.west)}</Cell>
                            </Row>
                        ))}
                    </Table>
                </Section>
                <Section title="Further reading">
                    <Link
                        href="https://example.com/reports"
                        className="text-teal-700 underline"
                    >
                        <Text>All reports on example.com</Text>
                    </Link>
                    <Link
                        href="#highlights-end"
                        className="text-teal-700 underline"
                    >
                        <Text>Back to the highlights</Text>
                    </Link>
                    <Text id="highlights-end" className="text-gray-700">
                        End of the report.
                    </Text>
                </Section>
            </Page>
        </Document>
    )
}
