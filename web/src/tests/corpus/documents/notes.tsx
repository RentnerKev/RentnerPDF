// Notes: in texts, headings, spans and lines of several paragraphs, in the
// corners of the page, of boxes, links and cells, several at one place, with
// titles, dates and colors, in a header, in turned and clipped boxes, from
// right to left, and on the next page.
import {
    Cell,
    Document,
    Footer,
    Header,
    Link,
    Note,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const terms =
    'The delivery is on the agreed day between 8 and 12 o’clock. Somebody has to be there to accept it, because the drivers do not leave parcels at the door. '

export function Notes(): PdfElement {
    return (
        <Document title="Notes" lang="en" tagged>
            <Page size="A5" className="p-page text-sm">
                <Header className="border-b pb-2">
                    <Text>
                        Offer 2026-0042
                        <Note>The number changes with every version.</Note>
                    </Text>
                </Header>
                <Footer>
                    <Text className="text-right text-xs">
                        Page <PageNumber />
                    </Text>
                </Footer>
                <Note title="Sales" date="2026-12-30T09:30:00Z">
                    A draft: please check it until Friday.
                </Note>
                <Note title="Accounting" color="#fda4af">
                    {'The VAT ID is missing.\nPlease ask for it.'}
                </Note>
                <Text role="h1" className="my-4 text-xl font-bold">
                    Offer
                    <Note title="Kim" color="#93c5fd">
                        Größe und Preis prüfen: 1.200 €
                    </Note>
                </Text>
                <Text className="mb-3 text-justify">
                    {terms}
                    <Note>Is that still right?</Note>
                    {terms}
                    <Text className="font-bold text-red-700">
                        Please read
                        <Note color="#86efac">One</Note>
                        <Note color="#86efac">Two</Note>
                    </Text>{' '}
                    this too.
                </Text>
                <View className="mb-3 flex gap-3">
                    <View className="h-20 flex-1 rounded-lg border bg-gray-100 p-3">
                        <Note title="Design">Another color?</Note>
                        <Text>A box with a note in its corner</Text>
                    </View>
                    <View className="h-20 w-10 bg-blue-100">
                        <Note>1</Note>
                        <Note>2</Note>
                        <Note>3</Note>
                    </View>
                    <View className="m-3 h-14 w-14 rotate-45 bg-amber-200">
                        <Note>Upright in a turned box</Note>
                    </View>
                </View>
                <Table
                    className="mb-3"
                    columns={[{ width: '1fr' }, { width: '30mm' }]}
                    cellClassName="border p-1"
                >
                    <Row header>
                        <Cell>Item</Cell>
                        <Cell>Amount</Cell>
                    </Row>
                    <Row>
                        <Cell>
                            Desk<Note>Oak or beech?</Note>
                        </Cell>
                        <Cell className="text-right">
                            1,200.00<Note>Without the discount</Note>
                        </Cell>
                    </Row>
                    <Row>
                        <Cell>
                            <Text>Chair</Text>
                            <Note>In the corner of the cell</Note>
                        </Cell>
                        <Cell>
                            <Note>The amount is missing.</Note>
                        </Cell>
                    </Row>
                </Table>
                <Text className="mb-3 w-40 truncate">
                    A text that is too long for its box
                    <Note>The end is cut off.</Note>
                </Text>
                <Text dir="rtl" className="mb-3">
                    From the right<Note>Next to the last word</Note>
                </Text>
                <Link
                    href="https://example.com/terms"
                    className="mb-3 w-40 border p-2"
                >
                    <Note>Check the address.</Note>
                    <Text>Our terms</Text>
                </Link>
                <Text>
                    {terms.repeat(6)}
                    <Note>At the end, on the next page</Note>
                </Text>
            </Page>
        </Document>
    )
}
