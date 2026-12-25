// `indent-*`: first lines moved in and out, with every way of breaking and
// aligning lines, in right-to-left text, with inline boxes, in columns as
// wide as their content, and in a paragraph that continues on the next page.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const prose =
    'A new paragraph starts a little further in, so the reader sees where the next thought begins without a gap between the paragraphs.'
const hebrew =
    'שלום עולם, זהו משפט ארוך מספיק כדי להישבר לכמה שורות בתוך התיבה הצרה הזאת.'

const variants = [
    'indent-8',
    'indent-8 text-justify',
    'indent-8 text-center',
    'indent-8 text-right',
    'indent-8 text-pretty',
    'indent-8 text-balance',
    'indent-[25%]',
    'pl-6 -indent-6',
] as const

function Sample({ className }: { className: string }): PdfElement {
    return (
        <View className="border border-gray-300 p-2">
            <Text className="mb-1 text-[7pt] text-teal-800">{className}</Text>
            <Text className={`bg-teal-50 ${className}`}>{prose}</Text>
        </View>
    )
}

export function TextIndent(): PdfElement {
    return (
        <Document title="Text indent" lang="en">
            <Page size="A5" className="p-[10mm] text-[9pt]">
                <View className="grid grid-cols-2 gap-2">
                    {variants.map((className) => (
                        <Sample key={className} className={className} />
                    ))}
                </View>
                <View className="mt-3 w-1/2 border border-gray-300 p-2">
                    <Text lang="he" dir="rtl" className="bg-teal-50 indent-8">
                        {hebrew}
                    </Text>
                </View>
                <View className="mt-3 flex flex-row items-start gap-3">
                    <Text className="bg-teal-50 indent-4">As wide</Text>
                    <Text className="bg-teal-50 indent-[50%]">As its text</Text>
                    <Text className="w-28 truncate bg-teal-50 indent-4">
                        {prose}
                    </Text>
                    <Text className="bg-teal-50 indent-4">
                        <Text className="bg-amber-200 underline">Marked</Text>
                        {' text\nafter a break'}
                    </Text>
                </View>
            </Page>
            <Page
                size={{ width: 220, height: 110 }}
                className="p-4 text-[9pt] indent-8"
            >
                <Text>{`${prose} ${prose} ${prose}`}</Text>
                <Text>The next paragraph.</Text>
            </Page>
        </Document>
    )
}
