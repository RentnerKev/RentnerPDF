/** @jsxImportSource @rentnerkev/pdf */
// A multi-page report with page templates: no header on the first page, a
// running header with the current chapter (a marker) on the others, and
// "Page x of y" in the footer. Headings with a role become bookmarks.
import {
    Document,
    Footer,
    Header,
    Keep,
    Marker,
    Page,
    PageNumber,
    Text,
    TotalPages,
    View,
    type PdfNode,
} from '@rentnerkev/pdf'

const words = [
    'inspection',
    'measurement',
    'system',
    'maintenance',
    'result',
    'limit',
    'protocol',
    'acceptance',
    'review',
    'schedule',
]

/** Deterministic filler text: `count` sentences built from `words`. */
function sentences(seed: number, count: number): string {
    return Array.from({ length: count }, (_, sentence) => {
        const length = 8 + ((seed + sentence * 3) % 5)
        const body = Array.from(
            { length },
            (_entry, word) =>
                words[(seed * 5 + sentence * 7 + word * 3) % words.length],
        ).join(' ')
        return `${body.charAt(0).toUpperCase()}${body.slice(1)}.`
    }).join(' ')
}

function Chapter({
    title,
    seed,
    children,
}: {
    title: string
    seed: number
    children?: PdfNode
}) {
    return (
        <View className="mb-6">
            <Text
                role="h2"
                marker="chapter"
                className="mb-2 text-[13pt] font-bold text-teal-800 keep-with-next"
            >
                {title}
            </Text>
            {Array.from({ length: 4 }, (_, index) => (
                <Text className="mb-2">{sentences(seed + index, 6)}</Text>
            ))}
            {children}
        </View>
    )
}

function ReportHeader() {
    return (
        <Header className="mb-4 flex justify-between border-b border-teal-700 pb-1 text-[8pt] text-gray-600">
            <Text className="font-bold">Inspection report 2026</Text>
            <Text>
                <Marker name="chapter" />
            </Text>
        </Header>
    )
}

function ReportFooter() {
    return (
        <Footer className="mt-4 text-right text-[8pt] text-gray-500">
            <Text>
                Page <PageNumber /> of <TotalPages />
            </Text>
        </Footer>
    )
}

export default function Report() {
    return (
        <Document title="Inspection report 2026" lang="en">
            <Page
                size="A4"
                className="px-[20mm] py-[15mm] text-[10pt] leading-[15pt] text-gray-900"
            >
                <ReportHeader />
                <Header on="first" />
                <Text role="h1" className="mb-6 text-[20pt] font-bold">
                    Inspection report 2026
                </Text>
                <Chapter title="1 Scope" seed={1} />
                <Chapter title="2 Measurements" seed={11} />
                <Keep className="mb-6 border border-teal-700 bg-teal-50 p-3">
                    <Text className="font-bold">Summary</Text>
                    <Text>{sentences(40, 3)}</Text>
                </Keep>
                <Chapter title="3 Findings" seed={21} />
                <Chapter title="4 Recommendations" seed={31} />
                <Chapter title="5 Schedule" seed={41} />
                <ReportFooter />
            </Page>
        </Document>
    )
}
