// Multi-page flow on A5: paragraphs that split across pages with widows and
// orphans, headings kept with the next block, boxes that must not split,
// forced page breaks, and flex rows and grids that continue on the next page.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const words = [
    'Abschnitt',
    'Seite',
    'Umbruch',
    'Absatz',
    'Zeile',
    'Inhalt',
    'Bericht',
    'Ergebnis',
    'Prüfung',
    'Messung',
    'Wartung',
    'Planung',
    'Übersicht',
    'Änderung',
    'Kontrolle',
    'Termin',
]

/** Deterministic filler text: `count` sentences built from `words`. */
function sentences(seed: number, count: number): string {
    return Array.from({ length: count }, (_, sentence) => {
        const length = 7 + ((seed + sentence * 5) % 6)
        const body = Array.from(
            { length },
            (_entry, word) =>
                words[(seed * 7 + sentence * 3 + word * 5) % words.length],
        ).join(' ')
        return `${body}.`
    }).join(' ')
}

function Heading({ children }: { children?: PdfNode }): PdfElement {
    return (
        <Text
            role="h2"
            className="mt-4 mb-1 text-base font-bold break-after-avoid text-indigo-900"
        >
            {children}
        </Text>
    )
}

function Paragraph({
    seed,
    count,
}: {
    seed: number
    count: number
}): PdfElement {
    return (
        <Text role="p" className="mb-2 text-justify">
            {sentences(seed, count)}
        </Text>
    )
}

export function Pagination(): PdfElement {
    return (
        <Document title="Pagination" lang="de-DE">
            <Page
                size="A5"
                className="px-[15mm] py-[14mm] text-[9pt] leading-[13pt] text-gray-900 widows-3 orphans-3"
            >
                <Text role="h1" className="text-xl font-bold">
                    Seitenumbrüche
                </Text>
                <Text className="mb-2 text-gray-600">
                    Fließtext über mehrere A5-Seiten mit Umbruchregeln.
                </Text>

                <Heading>1 Langer Absatz</Heading>
                <Paragraph seed={1} count={9} />
                <Paragraph seed={2} count={14} />

                <Heading>2 Kasten ohne Umbruch</Heading>
                <Paragraph seed={3} count={4} />
                <View className="mb-2 border-l-4 border-amber-500 bg-amber-50 p-2 break-inside-avoid">
                    <Text className="font-bold">Hinweis</Text>
                    <Text>{sentences(4, 7)}</Text>
                </View>
                <Paragraph seed={5} count={6} />

                <Heading>3 Liste in Flex-Zeilen</Heading>
                {Array.from({ length: 18 }, (_, index) => (
                    <View
                        key={index}
                        className={`flex flex-row gap-2 py-0.5 ${index % 2 === 0 ? 'bg-gray-100' : ''}`}
                    >
                        <Text className="w-[8mm] text-right text-gray-500">
                            {index + 1}
                        </Text>
                        <Text className="flex-1">
                            {sentences(10 + index, 1)}
                        </Text>
                    </View>
                ))}

                <Text
                    role="h2"
                    className="mb-1 text-base font-bold break-before-page text-indigo-900"
                >
                    4 Neues Kapitel auf neuer Seite
                </Text>
                <Paragraph seed={6} count={5} />
                <View className="grid grid-cols-2 gap-3">
                    <Text>{sentences(7, 6)}</Text>
                    <Text>{sentences(8, 6)}</Text>
                </View>
                <Heading>5 Abschluss</Heading>
                <Paragraph seed={9} count={12} />
                <Text className="mt-2 text-right text-gray-500 italic">
                    Ende des Dokuments
                </Text>
            </Page>
        </Document>
    )
}
