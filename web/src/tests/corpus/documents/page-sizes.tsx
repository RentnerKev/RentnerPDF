// Page templates: named sizes, landscape orientation, explicit dimensions,
// page padding and backgrounds, and a template whose content continues on a
// second page of the same size.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

function Label({
    title,
    detail,
}: {
    title: string
    detail: string
}): PdfElement {
    return (
        <View className="flex flex-col gap-1 border-2 border-gray-800 bg-white p-3">
            <Text role="h1" className="text-xl font-bold">
                {title}
            </Text>
            <Text className="text-xs text-gray-600">{detail}</Text>
        </View>
    )
}

export function PageSizes(): PdfElement {
    return (
        <Document title="Page sizes" lang="en">
            <Page size="A5" className="bg-sky-50 p-[10mm]">
                <Label
                    title="A5 portrait"
                    detail="419.53 × 595.28 pt, padding 10mm, bg-sky-50"
                />
            </Page>
            <Page
                size="A5"
                orientation="landscape"
                className="bg-emerald-50 p-[10mm]"
            >
                <Label
                    title="A5 landscape"
                    detail="595.28 × 419.53 pt, orientation landscape"
                />
            </Page>
            <Page size="Letter" className="bg-amber-50 px-[1in] py-[0.75in]">
                <Label
                    title="US Letter"
                    detail="612 × 792 pt, padding 1in × 0.75in"
                />
            </Page>
            <Page size={{ width: 300, height: 200 }} className="bg-rose-50 p-4">
                <Label title="300 × 200 pt" detail="Explicit size in points" />
            </Page>
            <Page
                size={{ width: 300, height: 200 }}
                className="bg-violet-50 p-4 text-xs"
            >
                <Text className="mb-2 font-bold">
                    Continues on a second page of the same size
                </Text>
                {Array.from({ length: 20 }, (_, index) => (
                    <Text
                        key={index}
                    >{`Line ${index + 1} of a template that overflows its page.`}</Text>
                ))}
            </Page>
        </Document>
    )
}
