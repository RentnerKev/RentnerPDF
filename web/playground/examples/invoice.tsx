/** @jsxImportSource @rentnerkev/pdf */
// An invoice after DIN 5008 form B: letterhead with an SVG logo, address
// field with return address, info block, an item table with a totals row,
// and a footer with page numbers. All names and numbers are placeholders.
import {
    Cell,
    Document,
    Page,
    PageNumber,
    Row,
    Svg,
    Table,
    Text,
    TotalPages,
    View,
} from '@rentnerkev/pdf'

const logo = `<svg xmlns="http://www.w3.org/2000/svg" width="120" height="32" viewBox="0 0 120 32">
  <rect width="32" height="32" rx="6" fill="#0f766e"/>
  <path d="M9 23V9h8a5 5 0 0 1 0 10h-8" fill="none" stroke="#fff" stroke-width="3"/>
  <text x="40" y="22" font-family="sans-serif" font-size="15" font-weight="700" fill="#134e4a">Example</text>
</svg>`

interface Item {
    readonly text: string
    readonly quantity: number
    /** Unit price in cents. */
    readonly price: number
}

const items: readonly Item[] = [
    {
        text: 'Server maintenance (monthly flat rate)',
        quantity: 1,
        price: 48000,
    },
    {
        text: 'Workstation setup incl. data transfer',
        quantity: 3,
        price: 12000,
    },
    { text: 'Firewall licence, 12 months', quantity: 1, price: 39900 },
    { text: 'On-site support (hours)', quantity: 4, price: 9500 },
]

const euro = { minorUnits: 2, decimal: ',', group: '.', suffix: ' €' }
const net = items.reduce((sum, item) => sum + item.quantity * item.price, 0)
const vat = Math.round(net * 0.19)

function Info({ label, value }: { label: string; value: string }) {
    return (
        <View className="flex justify-between gap-4">
            <Text className="text-gray-500">{label}</Text>
            <Text>{value}</Text>
        </View>
    )
}

export default (
    <Document title="Invoice INV-2026-0042" lang="en">
        <Page
            size="A4"
            className="pt-[15mm] pr-[20mm] pb-[12mm] pl-[25mm] text-[10pt] text-gray-900"
            footer={
                <View className="flex justify-between border-t border-gray-300 pt-1 text-[8pt] text-gray-500">
                    <Text>
                        Example Ltd · 1 Sample Street · 12345 Sample Town
                    </Text>
                    <Text>
                        Page <PageNumber /> of <TotalPages />
                    </Text>
                </View>
            }
        >
            <View className="mb-[12mm] flex items-start justify-between">
                <Svg src={logo} alt="Example Ltd" className="w-[40mm]" />
                <View className="text-right text-[8pt] text-gray-600">
                    <Text className="font-bold text-gray-900">Example Ltd</Text>
                    <Text>1 Sample Street</Text>
                    <Text>12345 Sample Town</Text>
                </View>
            </View>
            <View className="mb-[10mm] flex justify-between">
                <View className="w-[85mm]">
                    <Text className="mb-2 text-[7pt] text-gray-500">
                        Example Ltd · 1 Sample Street · 12345 Sample Town
                    </Text>
                    <Text>Sample Customer Inc.</Text>
                    <Text>Purchasing department</Text>
                    <Text>23 Example Road</Text>
                    <Text>54321 Example City</Text>
                </View>
                <View className="w-[70mm] text-[9pt]">
                    <Info label="Invoice no." value="INV-2026-0042" />
                    <Info label="Customer no." value="C-10007" />
                    <Info label="Date" value="01.12.2026" />
                </View>
            </View>
            <Text role="h1" className="mb-4 text-[14pt] font-bold">
                Invoice INV-2026-0042
            </Text>
            <Table
                columns={[
                    { width: '1fr' },
                    { width: '15mm', align: 'right' },
                    { width: '28mm', align: 'right', format: euro },
                    { width: '28mm', align: 'right', format: euro },
                ]}
                cellClassName="px-1 py-1"
                repeatFooter={false}
            >
                <Row header className="border-b border-gray-900 font-bold">
                    <Cell>Item</Cell>
                    <Cell>Qty</Cell>
                    <Cell>Unit price</Cell>
                    <Cell>Amount</Cell>
                </Row>
                {items.map((item) => (
                    <Row className="even:bg-gray-100">
                        <Cell>{item.text}</Cell>
                        <Cell>{item.quantity}</Cell>
                        <Cell value={item.price} />
                        <Cell value={item.quantity * item.price} />
                    </Row>
                ))}
                <Row footer className="border-t border-gray-900">
                    <Cell colSpan={3}>Net</Cell>
                    <Cell value={net} />
                </Row>
                <Row footer>
                    <Cell colSpan={3}>VAT 19 %</Cell>
                    <Cell value={vat} />
                </Row>
                <Row footer className="font-bold">
                    <Cell colSpan={3}>Total</Cell>
                    <Cell value={net + vat} />
                </Row>
            </Table>
            <Text className="mt-[10mm]">
                Please transfer the total within 14 days. Thank you for your
                order.
            </Text>
        </Page>
    </Document>
)
