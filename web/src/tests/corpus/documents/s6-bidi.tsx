// S6 typography corpus, bidirectional text: right-to-left paragraphs with
// numbers and mirrored brackets, right-to-left phrases inside left-to-right
// text, `text-start`/`text-end` in both directions, a justified
// right-to-left paragraph, `dir="auto"` per line, the `rtl:`/`ltr:` variants
// and logical padding, and right-to-left flex rows and tables. The Rust round trip test extracts the text of every
// `s6-*` document and compares it with the logical input.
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
        <View role="section" className="mt-4 flex flex-col gap-1">
            <Text
                role="h2"
                className="border-b border-gray-300 pb-0.5 text-xs font-bold text-gray-500"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

const products = [
    ['עט כדורי', '2', '₪ 12.50'],
    ['מחברת', '5', '₪ 31.00'],
    ['מחשבון', '1', '₪ 89.90'],
] as const

export function S6Bidi(): PdfElement {
    return (
        <Document title="S6 bidi" lang="en">
            <Page size="A4" className="p-[15mm] text-sm text-gray-900">
                <Text role="h1" className="text-3xl leading-tight font-bold">
                    Bidirectional text
                </Text>

                <Section title="Arabic paragraph (dir rtl)">
                    <Text dir="rtl" lang="ar" className="text-base">
                        النص العربي يتصل حروفه ببعضها، ويكتب من اليمين إلى
                        اليسار مع الأرقام 2026 والكلمات English. الفاتورة رقم
                        123 بتاريخ 01.12.2026.
                    </Text>
                </Section>

                <Section title="Hebrew with numbers and mirrored brackets">
                    <Text dir="rtl" lang="he" className="text-base">
                        שלום עולם! הגרסה 2.5 של RentnerPDF תומכת בטקסט דו-כיווני
                        (bidi) ובמספרים כמו 1,234 [בסוגריים].
                    </Text>
                </Section>

                <Section title="Right-to-left phrases in left-to-right text">
                    <Text>
                        The phrases «مرحبا بالعالم» and «שלום עולם» both mean
                        hello world; the numbers 123 and ٤٥٦ stay intact.
                    </Text>
                </Section>

                <Section title="Start and end alignment">
                    <View dir="ltr" className="flex flex-col">
                        <Text className="text-start">Start of a line</Text>
                        <Text className="text-end">End of a line</Text>
                    </View>
                    <View dir="rtl" className="flex flex-col">
                        <Text className="text-start">תחילת השורה</Text>
                        <Text className="text-end">סוף השורה</Text>
                    </View>
                </Section>

                <Section title="Justified right-to-left paragraph">
                    <Text dir="rtl" lang="he" className="w-[80mm] text-justify">
                        הטקסט הזה מיושר לשני הצדדים: הרווחים בין המילים גדלים עד
                        שכל שורה ממלאת את הרוחב, והשורה האחרונה נשארת צמודה
                        להתחלה בצד ימין.
                    </Text>
                </Section>

                <Section title="dir auto per line of input">
                    <Text dir="auto">
                        {'مرحبا بكم في المكتبة\nWelcome to the library'}
                    </Text>
                </Section>

                <Section title="Variants and logical sides in a flex row">
                    <View dir="rtl" className="flex flex-row gap-2">
                        {['ראשון', 'שני', 'שלישי'].map((label) => (
                            <Text
                                key={label}
                                className="border-s-4 border-sky-600 bg-sky-50 py-1 ps-2 pe-6 rtl:text-sky-800 ltr:text-red-700"
                            >
                                {label}
                            </Text>
                        ))}
                    </View>
                </Section>

                <Section title="Right-to-left table">
                    <Table
                        dir="rtl"
                        columns={[
                            { width: '1fr' },
                            { width: '20mm' },
                            { width: '30mm' },
                        ]}
                        cellClassName="px-[1.5mm] py-[1mm]"
                        className="border-b border-gray-900"
                    >
                        <Row
                            header
                            className="border-b border-gray-900 bg-sky-800 font-bold text-white"
                        >
                            <Cell className="text-start">מוצר</Cell>
                            <Cell className="text-end">כמות</Cell>
                            <Cell className="text-end">מחיר</Cell>
                        </Row>
                        {products.map(([product, quantity, price]) => (
                            <Row key={product} className="odd:bg-gray-100">
                                <Cell className="text-start">{product}</Cell>
                                <Cell className="text-end">{quantity}</Cell>
                                <Cell className="text-end">{price}</Cell>
                            </Row>
                        ))}
                    </Table>
                </Section>
            </Page>
        </Document>
    )
}
