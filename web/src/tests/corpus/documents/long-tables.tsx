// Long tables and page layout: a bound account statement on A4 whose
// margins mirror on even pages (the wide inner margin swaps sides) and whose
// header shows a running section marker, with the page number on the outer
// side of odd and even pages. A logo and both tables set the marker. The
// statement is a data table with element rows mixed in: an account row
// above the column headers, a month row before the first booking of each
// month and a note below the totals. Custom cells mark direct debits with a
// badge, show negative amounts in red and set a long note in italics; with
// `splitRows` the note's row splits across a page break below the repeated
// header. An appendix element table splits its tall rows too, except one
// that avoids breaks inside.
import {
    Cell,
    Document,
    Image,
    Marker,
    Page,
    PageNumber,
    type PdfNode,
    Row,
    Table,
    type TableColumn,
    Text,
    View,
} from '../../../index.ts'
import { corpusImage } from '../images.ts'

interface Booking {
    readonly date: string
    readonly text: string
    readonly kind: 'debit' | 'transfer' | 'note'
    /** Cents. */
    readonly amount: number
}

const texts = [
    'Miete Büro',
    'Strom',
    'Hosting',
    'Telefon',
    'Lizenz',
    'Porto',
    'Wartung Server',
    'Gutschrift Kunde',
]

const months = ['Januar', 'Februar', 'März']

function two(value: number): string {
    return String(value).padStart(2, '0')
}

/** Deterministic filler text: `count` numbered sentences. */
function sentences(topic: string, count: number): string {
    return Array.from(
        { length: count },
        (_, index) =>
            `${topic} ${index + 1}: Der Beleg wurde geprüft, der Kostenstelle ${100 + index * 7} zugeordnet und mit dem Vertrag abgestimmt.`,
    ).join(' ')
}

/** The booking whose long note splits across a page break. */
const noteIndex = 38

const bookings: readonly Booking[] = Array.from({ length: 90 }, (_, index) => ({
    date: `${two((index % 30) + 1)}.${two(Math.floor(index / 30) + 1)}.2026`,
    text:
        index === noteIndex
            ? sentences('Hinweis', 28)
            : (texts[(index * 5) % texts.length] ?? ''),
    kind: index === noteIndex ? 'note' : index % 3 === 0 ? 'debit' : 'transfer',
    amount: ((index * 7_919) % 120_000) - 50_000,
}))

const columns = [
    { key: 'date', header: 'Datum', width: '22mm' },
    {
        key: 'text',
        header: 'Buchungstext',
        width: '1fr',
        className: 'text-gray-700',
        cell: (booking) => {
            if (booking.kind === 'note') return <Cell className="italic" />
            if (booking.kind !== 'debit') return null
            return (
                <Cell>
                    <View className="flex flex-row items-center gap-1">
                        <Text className="bg-gray-200 px-[2pt] text-[6pt] font-bold">
                            LS
                        </Text>
                        <Text>{booking.text}</Text>
                    </View>
                </Cell>
            )
        },
    },
    {
        key: 'amount',
        header: 'Betrag',
        width: '28mm',
        align: 'right',
        sum: true,
        format: { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' },
        cell: (booking) =>
            booking.amount < 0 ? <Cell className="text-red-700" /> : null,
    },
] satisfies TableColumn<Booking, PdfNode>[]

const appendix = [
    ['Kontoführung', sentences('Gebühr', 3), false],
    ['Zinsen', sentences('Zins', 40), false],
    ['Vereinbarung', sentences('Klausel', 12), true],
    ['Kündigung', sentences('Frist', 30), false],
] as const

function header(side: 'odd' | 'even') {
    return (
        <View
            className={`mb-2 flex justify-between border-b border-gray-400 pb-1 ${side === 'odd' ? 'flex-row' : 'flex-row-reverse'}`}
        >
            <Text className="font-bold">
                <Marker name="section" />
            </Text>
            <Text>
                Seite <PageNumber />
            </Text>
        </View>
    )
}

export function LongTables() {
    return (
        <Document title="Kontoauszug 2026" lang="de-DE">
            <Page
                size="A4"
                mirrorMargins
                className="pt-[12mm] pr-[12mm] pb-[12mm] pl-[25mm] text-[8pt]"
                header={header('odd')}
                even={{ header: header('even') }}
            >
                <Image
                    src={corpusImage('images/rgb.png')}
                    alt="Logo"
                    className="mb-2 h-[12mm] w-[12mm]"
                    marker={{ name: 'section', value: 'Kontoauszug' }}
                />
                <Text role="h1" className="mb-2 text-[12pt] font-bold">
                    Kontoauszug 2026
                </Text>
                <Table
                    data={bookings}
                    columns={columns}
                    marker={{ name: 'section', value: 'Buchungen' }}
                    splitRows
                    cellClassName="px-1 py-[1pt]"
                    rowClassName="odd:bg-gray-100"
                    headerClassName="font-bold border-b border-gray-400"
                    totals={{ label: 'Summe', className: 'font-bold border-t' }}
                    runningTotals={{
                        carryForwardLabel: 'Übertrag',
                        broughtForwardLabel: 'Übertrag',
                        className: 'font-semibold bg-gray-50',
                    }}
                    className="mb-4"
                >
                    <Row header className="bg-gray-200 font-bold">
                        <Cell colSpan={3}>Konto 4711 · Geschäftskonto</Cell>
                    </Row>
                    {months.map((month, index) => (
                        <Row before={index * 30} className="font-semibold">
                            <Cell colSpan={3}>{month} 2026</Cell>
                        </Row>
                    ))}
                    <Row footer className="text-[7pt] text-gray-600">
                        <Cell colSpan={3}>
                            Alle Beträge in Euro, Lastschriften mit LS.
                        </Cell>
                    </Row>
                </Table>
                <Table
                    columns={[{ width: '28mm' }, { width: '1fr' }]}
                    marker={{ name: 'section', value: 'Anhang' }}
                    splitRows
                    cellClassName="px-1 py-[2pt] align-top"
                >
                    <Row header className="font-bold border-b">
                        <Cell>Position</Cell>
                        <Cell>Erläuterung</Cell>
                    </Row>
                    {appendix.map(([title, text, whole]) => (
                        <Row
                            className={
                                whole
                                    ? 'border-b border-gray-200 break-inside-avoid'
                                    : 'border-b border-gray-200'
                            }
                        >
                            <Cell className="font-semibold">{title}</Cell>
                            <Cell>{text}</Cell>
                        </Row>
                    ))}
                </Table>
            </Page>
        </Document>
    )
}
