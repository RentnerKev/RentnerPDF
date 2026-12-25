// Text styles from `className` and `style`: the type scale, weights and
// italics, colors, letter spacing, case transforms, line heights, alignment,
// forced line breaks, German text with umlauts and ligatures, and `lang`.
import { Document, Page, Text, View } from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const sizes = [
    'text-xs',
    'text-sm',
    'text-base',
    'text-lg',
    'text-xl',
    'text-2xl',
    'text-3xl',
] as const

const colors = [
    'text-red-600',
    'text-orange-600',
    'text-amber-600',
    'text-green-700',
    'text-sky-600',
    'text-indigo-600',
    'text-fuchsia-600',
    'text-gray-500',
] as const

const sample =
    'Zwölf Boxkämpfer jagen Viktor quer über den großen Sylter Deich.'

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
                className="border-b border-gray-300 pb-0.5 text-xs font-bold tracking-widest text-gray-500 uppercase"
            >
                {title}
            </Text>
            {children}
        </View>
    )
}

export function Typography(): PdfElement {
    return (
        <Document title="Typography" lang="de-DE">
            <Page size="A4" className="p-[15mm] text-sm text-gray-900">
                <Text role="h1" className="text-3xl leading-tight font-bold">
                    Typografie
                </Text>
                <Text className="mt-1 text-gray-600">
                    Schriftgrade, Schnitte, Farben und Absatzformate aus
                    className und style.
                </Text>

                <Section title="Schriftgrade">
                    {sizes.map((size) => (
                        <Text key={size} className={size}>
                            {`${size}: ${sample}`}
                        </Text>
                    ))}
                </Section>

                <Section title="Schnitte">
                    <View className="flex flex-row flex-wrap gap-x-6 gap-y-1 text-base">
                        <Text className="font-normal">Regular 400</Text>
                        <Text className="font-bold">Bold 700</Text>
                        <Text className="italic">Italic 400</Text>
                        <Text className="font-bold italic">
                            Bold Italic 700
                        </Text>
                        <Text style={{ fontWeight: 700, fontStyle: 'italic' }}>
                            style-Objekt
                        </Text>
                    </View>
                </Section>

                <Section title="Farben">
                    <View className="flex flex-row flex-wrap gap-x-4 font-bold">
                        {colors.map((color) => (
                            <Text key={color} className={color}>
                                {color.replace('text-', '')}
                            </Text>
                        ))}
                        <Text style={{ color: 'oklch(45% 0.2 300)' }}>
                            oklch()
                        </Text>
                        <Text className="text-[#0f766e]">#0f766e</Text>
                    </View>
                </Section>

                <Section title="Laufweite und Großschreibung">
                    <Text className="tracking-tighter">
                        tracking-tighter: Laufweite verringert
                    </Text>
                    <Text className="tracking-normal">
                        tracking-normal: Laufweite normal
                    </Text>
                    <Text className="tracking-widest">
                        tracking-widest: Laufweite erhöht
                    </Text>
                    <Text style={{ letterSpacing: '0.2em' }}>
                        letterSpacing 0.2em
                    </Text>
                    <Text className="uppercase">uppercase: straße und maß</Text>
                    <Text className="lowercase">
                        LOWERCASE: GROSSE BUCHSTABEN
                    </Text>
                    <Text className="capitalize">
                        capitalize: jedes wort beginnt groß
                    </Text>
                </Section>

                <Section title="Ausrichtung und Zeilenhöhe">
                    <View className="grid grid-cols-3 gap-4 text-xs">
                        <Text className="text-left leading-tight">
                            text-left leading-tight: Ein Absatz mit mehreren
                            Zeilen, damit die Zeilenhöhe sichtbar wird.
                        </Text>
                        <Text className="text-center leading-normal">
                            text-center leading-normal: Ein Absatz mit mehreren
                            Zeilen, damit die Zeilenhöhe sichtbar wird.
                        </Text>
                        <Text className="text-right leading-loose">
                            text-right leading-loose: Ein Absatz mit mehreren
                            Zeilen, damit die Zeilenhöhe sichtbar wird.
                        </Text>
                    </View>
                    <Text className="mt-1 text-xs leading-[14pt]">
                        {
                            'Erzwungene Zeilenumbrüche:\nzweite Zeile\n  dritte Zeile mit führenden Leerzeichen'
                        }
                    </Text>
                </Section>

                <Section title="Fließtext">
                    <Text role="p" className="text-justify">
                        Die Schifffahrtsgesellschaft prüft die Auflagen für
                        Ladeflächen und Kühlräume. Ligaturen wie fi, fl und ff
                        sowie Unterschneidungen wie AV, Te und Yo werden von der
                        Formung übernommen; Umlaute (ä, ö, ü, Ä, Ö, Ü) und das ß
                        bleiben als Text kopierbar. Ziffern: 0123456789, Preise:
                        1.234,56 €, Datum: 01.12.2026.
                    </Text>
                    <Text
                        role="p"
                        lang="en-GB"
                        className="text-gray-700 italic"
                    >
                        An English paragraph tagged with its own language: the
                        quick brown fox jumps over the lazy dog, then files a
                        flawless office report.
                    </Text>
                </Section>
            </Page>
        </Document>
    )
}
