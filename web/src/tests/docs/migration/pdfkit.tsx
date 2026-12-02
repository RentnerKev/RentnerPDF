/** @jsxImportSource @rentnerkev/pdf */
// Snippets of docs/migrating-from-pdfkit.md: the RentnerPDF side of each
// PDFKit example, with the own JSX runtime. Placeholder data only.
const longText = 'Placeholder text. '.repeat(60)

// #region letter
import { Document, Page, Text } from '@rentnerkev/pdf'

// No coordinates and no cursor: boxes stack, and the footer repeats on
// every page inside the page padding.
const letter = (
    <Document title="Letter" author="Muster GmbH" lang="en">
        <Page
            size="A4"
            className="p-[57pt]"
            footer={<Text className="text-right">Muster GmbH</Text>}
        >
            <Text className="text-[16pt] font-bold">Dear Ms Musterfrau,</Text>
            <Text className="mt-[8pt] text-justify text-[10pt] leading-[1.4] text-gray-700">
                {longText}
            </Text>
        </Page>
    </Document>
)
// #endregion letter

// #region graphics
import { Svg, View } from '@rentnerkev/pdf'

const mark = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 120 40">
    <circle cx="20" cy="20" r="18" fill="#0f766e" />
    <path d="M 40 0 L 80 40 L 120 0 Z" fill="#115e59" />
</svg>`

const graphics = (
    <Page size="A4" className="p-[57pt]">
        {/* rect().fill() → a box with a background */}
        <View className="h-[40pt] bg-gray-100" />
        {/* moveTo().lineTo().stroke() → a border */}
        <View className="mt-[10pt] border-b-[0.5pt] border-gray-400" />
        {/* circle() and path() → SVG markup */}
        <Svg src={mark} alt="Logo mark" className="mt-[10pt] w-[120pt]" />
    </Page>
)
// #endregion graphics

// #region data
interface Booking {
    readonly text: string
    readonly cents: number
}

const bookings: Booking[] = Array.from({ length: 120 }, (_, index) => ({
    text: `Booking ${index + 1}`,
    cents: 1_000 + ((index * 7_919) % 90_000),
}))
// #endregion data

// #region statement
import { readFile, writeFile } from 'node:fs/promises'
import {
    createEngine,
    Image,
    PageNumber,
    Table,
    TotalPages,
    type TableColumn,
} from '@rentnerkev/pdf'

const engine = await createEngine({
    fonts: [
        await readFile('fonts/Brand-Regular.ttf'),
        await readFile('fonts/Brand-Bold.ttf'),
    ],
})
const logo = await readFile('logo.png')

// Amounts stay integer cents; the engine writes them with the format.
const columns = [
    { key: 'text', header: 'Booking', width: '1fr' },
    {
        key: 'cents',
        header: 'Amount',
        width: 120,
        align: 'right',
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
    },
] satisfies TableColumn<Booking>[]

// The table breaks between rows and repeats its header row on every page;
// the footer knows the page count.
const statement = (
    <Document title="Statement 2026-11" lang="en">
        <Page
            size="A4"
            className="p-[57pt] text-[9pt] leading-[normal]"
            footer={
                <Text className="text-right text-[7pt] text-gray-500">
                    Page <PageNumber /> of <TotalPages />
                </Text>
            }
        >
            <Image src={logo} alt="Logo" className="w-[120pt]" />
            <Text role="h1" className="mt-[12pt] text-[16pt] font-bold">
                Statement 2026-11
            </Text>
            <Text className="mb-[12pt] text-gray-500">
                Muster GmbH · Musterstraße 1 · 12345 Musterstadt
            </Text>
            <Table
                data={bookings}
                columns={columns}
                cellClassName="px-[4pt] py-[2pt]"
                headerClassName="font-bold"
                rowClassName="even:bg-gray-100"
            />
        </Page>
    </Document>
)

const pdf = await engine.render(statement)
await writeFile('statement.pdf', pdf)
// #endregion statement

const result = await engine.renderDetailed(letter)
const graphicsResult = await engine.renderDetailed(
    <Document title="Graphics">{graphics}</Document>,
)

export { engine, graphicsResult, pdf, result, statement }
