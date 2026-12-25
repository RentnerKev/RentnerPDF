// Page templates: an A5 preface numbered in lower-case Roman numerals, then
// an A4 report whose numbering restarts at 1. The report's first page has
// the letterhead stationery, no header and an empty footer that keeps the
// stationery's footer free; the other pages show a running chapter
// header that swaps sides on even pages, a footer with "Seite x von y" for
// the report and the page count of the whole document, and a taller closing
// footer on its last page; its table repeats a header row that shows the
// page it is on.
import {
    Cell,
    Document,
    Marker,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'
import { corpusImage } from '../images.ts'

const words = [
    'Prüfung',
    'Messung',
    'Anlage',
    'Wartung',
    'Ergebnis',
    'Grenzwert',
    'Protokoll',
    'Abnahme',
    'Kontrolle',
    'Bericht',
    'Übersicht',
    'Termin',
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
        return `${body}.`
    }).join(' ')
}

function Chapter({
    title,
    first,
    children,
}: {
    title: string
    first?: boolean
    children?: PdfNode
}): PdfElement {
    return (
        <View className={first === true ? '' : 'break-before-page'}>
            <Text
                role="h2"
                marker="chapter"
                className="mb-2 text-lg font-bold text-teal-800 break-after-avoid"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

function Paragraphs({
    seed,
    count,
}: {
    seed: number
    count: number
}): PdfElement {
    return (
        <>
            {Array.from({ length: count }, (_, index) => (
                <Text className="mb-2">{sentences(seed + index, 6)}</Text>
            ))}
        </>
    )
}

function RunningHeader({ even }: { even?: boolean }): PdfElement {
    const title = <Text className="font-bold">Prüfbericht 2026</Text>
    const chapter = (
        <Text>
            <Marker name="chapter" />
        </Text>
    )
    return (
        <View className="mb-4 flex justify-between border-b border-teal-700 pb-1 text-[8pt] text-gray-600">
            {even === true ? chapter : title}
            {even === true ? title : chapter}
        </View>
    )
}

function Footer(): PdfElement {
    return (
        <View className="mt-4 flex justify-between border-t border-gray-300 pt-1 text-[8pt] text-gray-600">
            <Text>
                Seite <PageNumber /> von <TotalPages scope="section" />
            </Text>
            <Text>
                Dokument: <TotalPages /> Seiten
            </Text>
        </View>
    )
}

function ClosingFooter(): PdfElement {
    return (
        <View className="mt-4 border-t-2 border-teal-700 pt-2 text-[8pt] text-gray-700">
            <Text className="font-bold">Ende des Berichts</Text>
            <View className="flex justify-between">
                <Text>
                    Musterbank · IBAN DE00 0000 0000 0000 0000 00 · BIC
                    XXXXDEXXXXX
                </Text>
                <Text>
                    Seite <PageNumber /> von <TotalPages scope="section" />
                </Text>
            </View>
        </View>
    )
}

export function PageTemplates(): PdfElement {
    return (
        <Document title="Page templates" lang="de-DE">
            <Page
                size="A5"
                numbering={{ format: 'lower-roman' }}
                className="px-[15mm] py-[12mm] text-[9pt] leading-[13pt] text-gray-900"
                footer={
                    <Text className="mt-3 text-center text-gray-500">
                        – <PageNumber /> –
                    </Text>
                }
            >
                <Text role="h1" className="mb-3 text-xl font-bold">
                    Vorwort
                </Text>
                <Paragraphs seed={1} count={7} />
            </Page>
            <Page
                size="A4"
                numbering={{ start: 1 }}
                className="px-[20mm] pt-[18mm] pb-[14mm] text-[10pt] leading-[15pt] text-gray-900"
                header={<RunningHeader />}
                even={{ header: <RunningHeader even /> }}
                footer={<Footer />}
                first={{
                    header: null,
                    // The stationery has its own footer: keep its area free.
                    footer: <View className="h-[16mm]" />,
                    letterhead: { src: corpusImage('pdf/letterhead.pdf') },
                }}
                last={{ footer: <ClosingFooter /> }}
            >
                <Text role="h1" className="mt-[30mm] mb-4 text-2xl font-bold">
                    Prüfbericht Anlage 7
                </Text>
                <Chapter title="1 Auftrag" first>
                    <Paragraphs seed={11} count={4} />
                </Chapter>
                <Chapter title="2 Messwerte">
                    <Text className="mb-2">{sentences(21, 3)}</Text>
                    <Table
                        columns={[
                            { width: '20mm' },
                            { width: '1fr' },
                            { width: '30mm', align: 'right' },
                        ]}
                        cellClassName="px-2 py-1"
                        className="text-[9pt]"
                    >
                        <Row header className="bg-teal-50 font-bold">
                            <Cell>Nr.</Cell>
                            <Cell>
                                Messpunkt (Seite <PageNumber />)
                            </Cell>
                            <Cell>Wert</Cell>
                        </Row>
                        {Array.from({ length: 70 }, (_, index) => (
                            <Row className="odd:bg-gray-50">
                                <Cell>{index + 1}</Cell>
                                <Cell>{sentences(index, 1)}</Cell>
                                <Cell>{`${(index * 37) % 1000} mV`}</Cell>
                            </Row>
                        ))}
                    </Table>
                </Chapter>
                <Chapter title="3 Bewertung">
                    <Paragraphs seed={31} count={5} />
                </Chapter>
            </Page>
        </Document>
    )
}
