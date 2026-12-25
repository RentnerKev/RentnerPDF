// Business tables: an account statement over several pages with a repeated
// header, zebra rows, `value` cells in euro format and running totals
// ("Übertrag"), then a service overview with column and row spans, header
// and footer rows, fixed, percentage, `fr` and `auto` columns and vertical
// alignment. All names and numbers are placeholders.
import { Cell, Document, Page, Row, Table, Text } from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }

const texts = [
    'Überweisung Musterkunde AG, Rechnung RE-2026-0042',
    'Lastschrift Beispielstrom GmbH',
    'Gutschrift Wartungsvertrag',
    'Kartenzahlung Bürobedarf Muster KG, Druckerpapier, Toner und Ordner für die Buchhaltung',
    'Dauerauftrag Miete Lager',
    'Zinsen',
]

/** Booking `index`: a date, a text and an amount in cents. */
function booking(index: number): readonly [string, string, number] {
    const day = String((index % 28) + 1).padStart(2, '0')
    const text = texts[index % texts.length] ?? ''
    const sign = index % 3 === 1 ? -1 : 1
    const cents = sign * (((index * 7919) % 250_000) + 1250)
    return [`${day}.11.2026`, text, cents]
}

const bookings = Array.from({ length: 46 }, (_, index) => booking(index))

const services: readonly (readonly [
    string,
    readonly (readonly [string, string, number])[],
])[] = [
    [
        'Infrastruktur',
        [
            ['Server-Wartung', 'monatlich', 48_000],
            ['Backup-Überwachung', 'täglich', 12_000],
        ],
    ],
    [
        'Sicherheit',
        [
            ['Firewall-Lizenz', 'jährlich', 34_900],
            ['Virenschutz, 25 Arbeitsplätze', 'jährlich', 62_500],
            ['Sicherheitsaudit', 'einmalig', 89_000],
        ],
    ],
]

function Statement(): PdfElement {
    return (
        <Table
            columns={[
                { width: '20mm' },
                { width: '1fr' },
                { width: 'auto', align: 'right', sum: true, format: euro },
            ]}
            cellClassName="px-[1.5mm] py-[1mm]"
            runningTotals={{
                carryForwardLabel: 'Übertrag',
                broughtForwardLabel: 'Übertrag aus Vorseite',
                className: 'bg-gray-200 font-bold',
            }}
            repeatFooter={false}
            className="mt-[4mm] border-b border-gray-900"
        >
            <Row
                header
                className="border-b border-gray-900 bg-blue-800 font-bold text-white"
            >
                <Cell>Datum</Cell>
                <Cell>Buchungstext</Cell>
                <Cell className="text-right">Betrag</Cell>
            </Row>
            {bookings.map(([date, text, cents]) => (
                <Row className="odd:bg-gray-100">
                    <Cell className="align-top">{date}</Cell>
                    <Cell>{text}</Cell>
                    <Cell
                        value={cents}
                        className={cents < 0 ? 'text-red-700' : undefined}
                    />
                </Row>
            ))}
            <Row footer className="border-t border-gray-900 font-bold">
                <Cell colSpan={2}>Saldo der Buchungen</Cell>
                <Cell
                    value={bookings.reduce(
                        (sum, [, , cents]) => sum + cents,
                        0,
                    )}
                />
            </Row>
        </Table>
    )
}

function Services(): PdfElement {
    const total = services
        .flatMap(([, rows]) => rows)
        .reduce((sum, [, , cents]) => sum + cents, 0)
    return (
        <Table
            columns={[
                { width: '25%' },
                { width: '1fr' },
                { width: 'auto', align: 'center' },
                { width: '24mm', align: 'right', format: euro },
            ]}
            cellClassName="border-b-[0.5pt] border-gray-300 px-[1.5mm] py-[1mm]"
            className="mt-[6mm] break-inside-avoid gap-x-[1mm]"
        >
            <Row header className="font-bold">
                <Cell colSpan={2} className="border-b border-gray-900">
                    Leistung
                </Cell>
                <Cell
                    colSpan={2}
                    className="border-b border-gray-900 text-center"
                >
                    Abrechnung
                </Cell>
            </Row>
            <Row header className="text-[7pt] text-gray-600">
                <Cell>Bereich</Cell>
                <Cell>Position</Cell>
                <Cell>Intervall</Cell>
                <Cell>Betrag</Cell>
            </Row>
            {services.flatMap(([area, rows]) =>
                rows.map(([name, interval, cents], index) => (
                    <Row>
                        {index === 0 ? (
                            <Cell
                                rowSpan={rows.length}
                                className="bg-blue-50 align-middle font-bold text-blue-800"
                            >
                                {area}
                            </Cell>
                        ) : null}
                        <Cell className="align-bottom">{name}</Cell>
                        <Cell>{interval}</Cell>
                        <Cell value={cents} />
                    </Row>
                )),
            )}
            <Row footer className="font-bold">
                <Cell colSpan={3} className="text-right">
                    Summe netto
                </Cell>
                <Cell value={total} />
            </Row>
        </Table>
    )
}

export function Tables(): PdfElement {
    return (
        <Document title="Kontoauszug November 2026" lang="de-DE">
            <Page
                size="A5"
                className="p-[12mm] text-[8pt] leading-[1.3] text-gray-900"
            >
                <Text role="h1" className="text-[14pt] font-bold text-blue-800">
                    Kontoauszug November 2026
                </Text>
                <Text className="mt-[1mm] text-gray-600">
                    Konto DE00 0000 0000 0000 0000 00 · Beispiel GmbH
                </Text>
                <Statement />
                <Text
                    role="h2"
                    className="mt-[8mm] text-[11pt] font-bold keep-with-next"
                >
                    Leistungsübersicht
                </Text>
                <Services />
            </Page>
        </Document>
    )
}
