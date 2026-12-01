// An invoice-like business letter after DIN 5008 form B, without tables:
// letterhead with a logo (PNG), fold and hole marks, address field with
// return address line, info block, subject, body text, items and totals as
// flex rows, closing and a footer. All names, addresses and numbers are
// placeholders.
//
// The page padding holds the margins; the absolutely positioned letterhead,
// marks and footer are measured from the paper edges.
import { Document, Image, Page, Text, View } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.ts'
import { corpusImage } from '../images.ts'

const sender = 'Beispiel GmbH · Musterstraße 1 · 12345 Musterstadt'

const recipient = [
    'Musterkunde AG',
    'Abteilung Einkauf',
    'z. Hd. Frau Erika Mustermann',
    'Beispielweg 23',
    '54321 Beispielstadt',
]

const info: readonly (readonly [string, string])[] = [
    ['Rechnungsnummer', 'RE-2026-0042'],
    ['Kundennummer', 'K-10007'],
    ['Rechnungsdatum', '01.12.2026'],
    ['Leistungszeitraum', '01.11.–30.11.2026'],
    ['Ansprechpartner', 'Max Mustermann'],
    ['Telefon', '+49 000 000000-0'],
]

const items: readonly (readonly [string, string, string, string])[] = [
    [
        'Wartung der Serverumgebung (Monatspauschale)',
        '1',
        '480,00 €',
        '480,00 €',
    ],
    [
        'Einrichtung Arbeitsplatz-PC inkl. Datenübernahme',
        '3',
        '95,00 €',
        '285,00 €',
    ],
    ['Firewall-Lizenz, Laufzeit 12 Monate', '1', '349,00 €', '349,00 €'],
    ['Anfahrtspauschale', '2', '35,00 €', '70,00 €'],
]

const totals: readonly (readonly [string, string])[] = [
    ['Nettobetrag', '1.184,00 €'],
    ['Umsatzsteuer 19 %', '224,96 €'],
]

const footer = [
    'Beispiel GmbH\nMusterstraße 1\n12345 Musterstadt',
    'Telefon +49 000 000000-0\ninfo@example.com\nwww.example.com',
    'Beispielbank\nIBAN DE00 0000 0000 0000 0000 00\nBIC XXXXDEXXXXX',
]

/** A horizontal mark at the left page edge; `className` sets `top` and width. */
function Mark({ className }: { className: string }): PdfElement {
    return (
        <View
            className={`absolute left-[5mm] border-t-[0.5pt] border-gray-400 ${className}`}
        />
    )
}

function ItemRow({
    cells,
    header = false,
}: {
    cells: readonly [string, string, string, string]
    header?: boolean
}): PdfElement {
    const [description, quantity, price, amount] = cells
    return (
        <View
            className={
                header
                    ? 'flex flex-row gap-2 border-b border-gray-900 pb-1 font-bold'
                    : 'flex flex-row gap-2 border-b-[0.5pt] border-gray-300 py-1'
            }
        >
            <Text className="flex-1">{description}</Text>
            <Text className="w-[14mm] text-right">{quantity}</Text>
            <Text className="w-[24mm] text-right">{price}</Text>
            <Text className="w-[24mm] text-right">{amount}</Text>
        </View>
    )
}

function TotalRow({
    label,
    value,
    strong = false,
}: {
    label: string
    value: string
    strong?: boolean
}): PdfElement {
    return (
        <View
            className={
                strong
                    ? 'flex flex-row justify-between border-t border-gray-900 pt-1 font-bold'
                    : 'flex flex-row justify-between'
            }
        >
            <Text>{label}</Text>
            <Text>{value}</Text>
        </View>
    )
}

export function Din5008Letter(): PdfElement {
    return (
        <Document
            title="Rechnung RE-2026-0042"
            author="Beispiel GmbH"
            subject="Rechnung für Leistungen im November 2026"
            keywords={['Rechnung', 'DIN 5008', 'Beispiel']}
            lang="de-DE"
        >
            <Page
                size="A4"
                className="pt-[45mm] pr-[20mm] pb-[30mm] pl-[25mm] text-[10pt] leading-[1.35] text-gray-900"
            >
                <Mark className="top-[105mm] w-[5mm]" />
                <Mark className="top-[148.5mm] w-[8mm]" />
                <Mark className="top-[210mm] w-[5mm]" />

                <View className="absolute top-[15mm] left-[25mm] right-[20mm] flex flex-row items-end justify-between border-b-2 border-blue-800 pb-2">
                    <View className="flex flex-row items-center gap-3">
                        <Image
                            src={corpusImage('images/rgb.png')}
                            alt="Logo der Beispiel GmbH"
                            className="h-[10mm]"
                        />
                        <Text
                            role="h1"
                            className="text-2xl font-bold tracking-wide text-blue-800 uppercase"
                        >
                            Beispiel GmbH
                        </Text>
                    </View>
                    <Text className="text-right text-[8pt] leading-snug text-gray-600">
                        {
                            'IT-Systeme · Netzwerke · Service\nMusterstraße 1 · 12345 Musterstadt'
                        }
                    </Text>
                </View>

                <View className="flex flex-row">
                    <View className="-ml-[5mm] h-[45mm] w-[85mm] px-[5mm]">
                        <View className="flex h-[17.7mm] flex-col justify-end pb-1">
                            <Text className="text-[7pt] text-gray-600">
                                {sender}
                            </Text>
                        </View>
                        <Text className="h-[27.3mm]">
                            {recipient.join('\n')}
                        </Text>
                    </View>
                    <View className="ml-[20mm] grid flex-1 grid-cols-[28mm_1fr] gap-x-2 pt-[5mm] text-[8pt] leading-normal">
                        {info.flatMap(([label, value]) => [
                            <Text
                                key={`${label}-label`}
                                className="text-gray-600"
                            >
                                {label}
                            </Text>,
                            <Text key={`${label}-value`}>{value}</Text>,
                        ])}
                    </View>
                </View>

                <Text role="h2" className="mt-[8.46mm] font-bold">
                    Rechnung RE-2026-0042
                </Text>
                <Text className="mt-[4.23mm]">
                    Sehr geehrte Frau Mustermann,
                </Text>
                <Text className="mt-[4.23mm]">
                    vielen Dank für Ihren Auftrag. Für die im November 2026
                    erbrachten Leistungen berechnen wir Ihnen die folgenden
                    Positionen. Die Leistungen wurden in Ihren Geschäftsräumen
                    und per Fernwartung erbracht.
                </Text>

                <View className="mt-[4.23mm] text-[9pt]">
                    <ItemRow
                        header
                        cells={[
                            'Beschreibung',
                            'Menge',
                            'Einzelpreis',
                            'Gesamt',
                        ]}
                    />
                    {items.map((cells) => (
                        <ItemRow key={cells[0]} cells={cells} />
                    ))}
                </View>

                <View className="mt-3 ml-auto flex w-[70mm] flex-col gap-1 text-[9pt]">
                    {totals.map(([label, value]) => (
                        <TotalRow key={label} label={label} value={value} />
                    ))}
                    <TotalRow
                        label="Rechnungsbetrag"
                        value="1.408,96 €"
                        strong
                    />
                </View>

                <Text className="mt-[4.23mm]">
                    Bitte überweisen Sie den Rechnungsbetrag bis zum 15.12.2026
                    unter Angabe der Rechnungsnummer auf das unten genannte
                    Konto. Bei Fragen zu dieser Rechnung erreichen Sie uns
                    werktags von 8 bis 17 Uhr.
                </Text>
                <Text className="mt-[4.23mm]">Mit freundlichen Grüßen</Text>
                <Text className="mt-[4.23mm]">
                    {'Beispiel GmbH\n\n\nMax Mustermann'}
                </Text>

                <View className="absolute right-[20mm] bottom-[10mm] left-[25mm] grid grid-cols-3 gap-4 border-t-[0.5pt] border-gray-400 pt-2 text-[7pt] leading-snug text-gray-600">
                    {footer.map((column) => (
                        <Text key={column}>{column}</Text>
                    ))}
                </View>
            </Page>
        </Document>
    )
}
