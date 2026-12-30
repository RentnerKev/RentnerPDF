// `<List>` and `<ListItem>`: bullets and numbers without a class, text next to
// nested lists and boxes, inline runs, the room for long numbers, a gap, own
// markers, right to left, two columns, and a list over a page break.
import {
    Cell,
    Document,
    Link,
    List,
    ListItem,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    View,
} from '../../../index.ts'
import type { PdfElement, PdfNode } from '../../../jsx/Types/element.types.ts'

const parts = ['the filter', 'the valve', 'the seal']

function Example({
    title,
    children,
}: {
    readonly title: string
    readonly children: PdfNode
}): PdfElement {
    return (
        <View className="break-inside-avoid">
            <Text className="mb-1 text-[8px] text-slate-500">{title}</Text>
            {children}
        </View>
    )
}

export function ListItems(): PdfElement {
    return (
        <Document title="List items" lang="en">
            <Page size="A5" className="p-8 text-[10px]">
                <Text role="h1" className="mb-3 text-base font-bold">
                    Cleaning the device
                </Text>
                <View className="grid grid-cols-2 gap-x-6 gap-y-4">
                    <Example title="Bullets">
                        <List>
                            {parts.map((part) => (
                                <ListItem>Clean {part}.</ListItem>
                            ))}
                        </List>
                    </Example>
                    <Example title="Numbers, and a list in an item">
                        <List ordered>
                            <ListItem>Remove the cover.</ListItem>
                            <ListItem>
                                Clean these parts:
                                <List>
                                    {parts.map((part) => (
                                        <ListItem>{part}</ListItem>
                                    ))}
                                </List>
                                Let them dry.
                            </ListItem>
                            <ListItem>Close the cover.</ListItem>
                        </List>
                    </Example>
                    <Example title="Inline runs">
                        <List className="marker:text-sky-700">
                            <ListItem>
                                Use <Text className="font-bold">warm</Text>{' '}
                                water, at most 40 °C, as the{' '}
                                <Link
                                    href="https://example.com/guide"
                                    className="text-sky-700 underline"
                                >
                                    guide
                                </Link>{' '}
                                says.
                            </ListItem>
                            <ListItem>
                                This is page <PageNumber />.
                            </ListItem>
                        </List>
                    </Example>
                    <Example title="Paragraphs and boxes">
                        <List ordered className="gap-2">
                            <ListItem>
                                <Text className="font-bold">Fill the tank</Text>
                                <Text>Up to the mark on the left.</Text>
                            </ListItem>
                            <ListItem>
                                Note the values:
                                <Table
                                    columns={[
                                        { width: '1fr' },
                                        { width: '1fr' },
                                    ]}
                                >
                                    <Row>
                                        <Cell className="border p-0.5">
                                            40 °C
                                        </Cell>
                                        <Cell className="border p-0.5">
                                            2 bar
                                        </Cell>
                                    </Row>
                                </Table>
                            </ListItem>
                        </List>
                    </Example>
                    <Example title="A list that goes on, with long numbers">
                        <List ordered start={99}>
                            <ListItem>Ninety-nine</ListItem>
                            <ListItem>One hundred</ListItem>
                            <ListItem className="font-bold">
                                One hundred and one
                            </ListItem>
                        </List>
                    </Example>
                    <Example title="Own markers and padding">
                        <List ordered className="list-[lower-alpha] ps-8">
                            <ListItem>First</ListItem>
                            <ListItem>Second</ListItem>
                        </List>
                        <List className="list-none ps-0">
                            <ListItem>Without markers</ListItem>
                        </List>
                    </Example>
                    <Example title="From right to left">
                        <View dir="rtl">
                            <List ordered>
                                <ListItem>
                                    Open
                                    <List>
                                        <ListItem>Filter</ListItem>
                                    </List>
                                </ListItem>
                                <ListItem>Close</ListItem>
                            </List>
                        </View>
                    </Example>
                    <Example title="In two columns">
                        <List className="columns-2 gap-4">
                            {parts.map((part) => (
                                <ListItem>{part}</ListItem>
                            ))}
                        </List>
                    </Example>
                </View>
                <Text className="mt-4 mb-1 text-[8px] text-slate-500">
                    Over a page break, with a gap
                </Text>
                <List ordered className="gap-3 text-sm">
                    {Array.from({ length: 12 }, (_, index) => (
                        <ListItem>
                            Step {index + 1} of the yearly check, with a text
                            that is longer than one line of the page.
                        </ListItem>
                    ))}
                </List>
            </Page>
        </Document>
    )
}
