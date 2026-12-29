// `QrCode`: the natural size, colors, transparency, the quiet zone, the levels
// of error correction, a large code with a version, and the places a code can
// be in: a header, a table, a flex row, a rotated and a cropped box.
import {
    Cell,
    Document,
    Header,
    Page,
    QrCode,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const link = 'https://example.com/orders/2026-0042'
const contact = [
    'BEGIN:VCARD',
    'VERSION:3.0',
    'N:Beispiel;Erika',
    'FN:Erika Beispiel',
    'ORG:Beispiel GmbH',
    'TITLE:Geschäftsführung',
    'TEL;TYPE=WORK:+49 30 12345678',
    'EMAIL:erika@example.com',
    'ADR:;;Beispielstraße 1;Berlin;;10115;Deutschland',
    'URL:https://example.com',
    'END:VCARD',
].join('\n')

function Labeled({
    label,
    children,
}: {
    label: string
    children: PdfElement
}): PdfElement {
    return (
        <View className="items-start flex flex-col gap-1">
            {children}
            <Text className="text-xs text-gray-600">{label}</Text>
        </View>
    )
}

export function QrCodes(): PdfElement {
    return (
        <Document title="QR codes" lang="en">
            <Page className="p-[15mm] text-sm">
                <Header className="flex flex-row items-center justify-between px-[15mm] pt-[5mm]">
                    <Text>Order 2026-0042</Text>
                    <QrCode
                        value="https://example.com"
                        alt="Our shop"
                        quietZone={false}
                        className="w-[9mm]"
                    />
                </Header>
                <Text role="h1" className="mt-6 text-xl font-bold">
                    QR codes
                </Text>
                <View className="mt-3 flex flex-row gap-6">
                    <Labeled label="Natural size">
                        <QrCode value={link} alt="Order 2026-0042" />
                    </Labeled>
                    <Labeled label="In a color">
                        <QrCode
                            value={link}
                            alt="Order 2026-0042"
                            className="text-blue-800"
                        />
                    </Labeled>
                    <Labeled label="Light on dark">
                        <QrCode
                            value={link}
                            alt="Order 2026-0042"
                            className="rounded-lg bg-slate-900 text-white"
                        />
                    </Labeled>
                    <Labeled label="Transparent">
                        <QrCode
                            value={link}
                            alt="Order 2026-0042"
                            className="bg-amber-100 text-black/70"
                        />
                    </Labeled>
                </View>
                <View className="mt-4 flex flex-row items-end gap-6">
                    {(['L', 'M', 'Q', 'H'] as const).map((level) => (
                        <Labeled label={`Level ${level}`}>
                            <QrCode
                                value={link}
                                alt="Order 2026-0042"
                                errorCorrection={level}
                                quietZone={false}
                            />
                        </Labeled>
                    ))}
                </View>
                <View className="mt-4 flex flex-row items-center gap-4">
                    <QrCode
                        value={contact}
                        alt="Contact data of Erika Beispiel"
                        className="w-[42mm] text-teal-900"
                    />
                    <Text className="min-w-0">
                        Scan the code to save the contact. A long text next to
                        the code does not make it smaller, because a scanner
                        needs its squares to be large enough.
                    </Text>
                    <QrCode
                        value="42"
                        alt="Rotated"
                        className="rotate-45 text-red-800"
                    />
                    <QrCode
                        value="42"
                        alt="Cropped"
                        className="h-[10mm] w-[20mm] object-cover text-purple-800"
                    />
                </View>
                <Table
                    columns={[{ width: '1fr' }, { width: 'auto' }]}
                    className="mt-4 border"
                    cellClassName="border p-2"
                >
                    <Row>
                        <Cell>Order 2026-0042</Cell>
                        <Cell>
                            <QrCode
                                value={link}
                                alt="Order 2026-0042"
                                className="w-[20mm]"
                            />
                        </Cell>
                    </Row>
                </Table>
            </Page>
        </Document>
    )
}
