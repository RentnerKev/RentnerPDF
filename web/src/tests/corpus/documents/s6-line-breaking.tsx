// S6 typography corpus, line breaking (Phase 6b): language-aware hyphenation
// in the five default languages (`en-GB` with the English patterns), soft
// hyphens with `hyphens-manual` and `hyphens-none`, justification (also with
// hyphenation, in a link and in a table cell), and greedy, total-fit
// (`text-pretty`) and balanced (`text-balance`) breaks of the same paragraph.
// The text round trip reads it like the other `s6-*` documents.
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
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const languages = [
    {
        lang: 'de-DE',
        text: 'Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und Leistungen des Abrechnungszeitraums.',
    },
    {
        lang: 'en-US',
        text: 'The quarterly documentation summarizes international transportation agreements and responsibilities.',
    },
    {
        lang: 'fr',
        text: 'La documentation trimestrielle résume les responsabilités administratives et les conditions contractuelles.',
    },
    {
        lang: 'es',
        text: 'La documentación trimestral resume las responsabilidades administrativas y las condiciones contractuales.',
    },
    {
        lang: 'it',
        text: 'La documentazione trimestrale riassume le responsabilità amministrative e le condizioni contrattuali.',
    },
    {
        lang: 'en-GB',
        text: 'The organisation acknowledges the comprehensive specifications of the maintenance programme.',
    },
] as const

const paragraph =
    'Bitte überweisen Sie den Rechnungsbetrag innerhalb von vierzehn Tagen auf das unten genannte Konto. Bei Fragen zu einzelnen Positionen steht Ihnen unser Kundenservice jederzeit gerne zur Verfügung.'

function Section({
    title,
    children,
}: {
    title: string
    children?: PdfNode
}): PdfElement {
    return (
        <View role="section" className="mt-4 flex flex-col gap-1.5">
            <Text
                role="h2"
                className="border-b border-gray-300 pb-0.5 text-xs font-bold tracking-widest text-gray-500 uppercase"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

function Labeled({
    label,
    children,
}: {
    label: string
    children?: PdfNode
}): PdfElement {
    return (
        <View className="flex flex-col gap-0.5">
            <Text className="text-[7pt] font-bold text-gray-500">{label}</Text>
            {children}
        </View>
    )
}

export function LineBreaking(): PdfElement {
    return (
        <Document title="Line breaking" lang="de-DE">
            <Page size="A4" className="p-[15mm] text-[9pt] text-gray-900">
                <Text role="h1" className="text-2xl leading-tight font-bold">
                    Zeilenumbruch
                </Text>
                <Text className="mt-1 text-gray-600 text-balance">
                    Silbentrennung nach Sprache, weiche Trennstriche, Blocksatz
                    und drei Umbruchverfahren für denselben Absatz.
                </Text>

                <Section title="Silbentrennung (hyphens-auto, lang)">
                    <View className="grid grid-cols-3 gap-x-5 gap-y-2">
                        {languages.map(({ lang, text }) => (
                            <Labeled key={lang} label={lang}>
                                <Text
                                    lang={lang}
                                    className="hyphens-auto text-justify"
                                >
                                    {text}
                                </Text>
                            </Labeled>
                        ))}
                    </View>
                </Section>

                <Section title="Weiche Trennstriche (U+00AD)">
                    <View className="flex flex-row gap-5">
                        <View className="w-[42mm]">
                            <Labeled label="hyphens-manual">
                                <Text>
                                    {
                                        'Rechnungs\u00ADbetrag und Liefer\u00ADbedingungen der Ver\u00ADsand\u00ADabteilung'
                                    }
                                </Text>
                            </Labeled>
                        </View>
                        <View className="w-[42mm]">
                            <Labeled label="hyphens-none">
                                <Text className="hyphens-none">
                                    {
                                        'Rechnungs\u00ADbetrag und Liefer\u00ADbedingungen der Ver\u00ADsand\u00ADabteilung'
                                    }
                                </Text>
                            </Labeled>
                        </View>
                        <View className="w-[42mm]">
                            <Labeled label="hyphens-auto">
                                <Text className="hyphens-auto">
                                    Rechnungsbetrag und Lieferbedingungen der
                                    Versandabteilung
                                </Text>
                            </Labeled>
                        </View>
                    </View>
                </Section>

                <Section title="Blocksatz (text-justify)">
                    <View className="grid w-[120mm] grid-cols-2 gap-x-5">
                        <Labeled label="text-justify">
                            <Text className="text-justify">{paragraph}</Text>
                        </Labeled>
                        <Labeled label="text-justify hyphens-auto">
                            <Text className="text-justify hyphens-auto">
                                {paragraph}
                            </Text>
                        </Labeled>
                    </View>
                    <Link
                        href="https://example.com/zahlungsbedingungen"
                        className="mt-1 w-[95mm]"
                    >
                        <Text className="text-justify text-indigo-700">
                            Ein Link im Blocksatz: Die vollständigen
                            Zahlungsbedingungen und Hinweise zum Widerruf finden
                            Sie auf unserer Website unter dem Abschnitt
                            Kundenservice.
                        </Text>
                    </Link>
                    <Table
                        className="mt-1 w-[120mm] text-[8pt]"
                        cellClassName="border border-gray-300 px-1 py-0.5 align-top"
                        columns={[{ width: '30mm' }, { width: '90mm' }]}
                    >
                        <Row>
                            <Cell className="font-bold">Position</Cell>
                            <Cell className="text-justify hyphens-auto">
                                Wartungsvereinbarung für
                                Datenverarbeitungsanlagen einschließlich
                                Fernwartung, Ersatzteilbevorratung und
                                Dokumentationspflichten.
                            </Cell>
                        </Row>
                    </Table>
                </Section>

                <Section title="Umbruchverfahren">
                    <View className="grid grid-cols-3 gap-x-5">
                        <Labeled label="greedy (Standard)">
                            <Text>{paragraph}</Text>
                        </Labeled>
                        <Labeled label="text-pretty">
                            <Text className="text-pretty">{paragraph}</Text>
                        </Labeled>
                        <Labeled label="text-pretty text-justify hyphens-auto">
                            <Text className="text-pretty text-justify hyphens-auto">
                                {paragraph}
                            </Text>
                        </Labeled>
                    </View>
                    <View className="mt-1 grid w-[150mm] grid-cols-2 gap-x-5">
                        <Labeled label="Überschrift, greedy">
                            <Text className="text-lg font-bold">
                                Bericht über die Prüfung des Jahresabschlusses
                                zum 31. Dezember 2026
                            </Text>
                        </Labeled>
                        <Labeled label="Überschrift, text-balance">
                            <Text className="text-lg font-bold text-balance">
                                Bericht über die Prüfung des Jahresabschlusses
                                zum 31. Dezember 2026
                            </Text>
                        </Labeled>
                    </View>
                </Section>
            </Page>
        </Document>
    )
}
