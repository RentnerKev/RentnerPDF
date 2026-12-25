// Chapters that start on a right page: blank pages with the header, footer
// and background of their template, a table row on a left page and a second
// page template.
import {
    Cell,
    Document,
    Marker,
    Page,
    PageNumber,
    Row,
    Table,
    Text,
    TotalPages,
    View,
} from '../../../index.ts'
import type { PdfElement } from '../../../jsx/Types/element.types.ts'

const size = { width: 240, height: 170 }

function Header({ side }: { side: 'left' | 'right' }): PdfElement {
    return (
        <Text className={`mb-2 border-b border-teal-600 pb-1 text-${side}`}>
            <Marker name="chapter" />
        </Text>
    )
}

function Footer(): PdfElement {
    return (
        <Text className="mt-2 text-center">
            <PageNumber /> / <TotalPages />
        </Text>
    )
}

function Chapter({ title }: { title: string }): PdfElement {
    return (
        <View className="break-before-right">
            <Text
                role="h1"
                className="mb-1 text-[14pt] font-bold"
                marker="chapter"
            >
                {title}
            </Text>
            <Text>This chapter starts on a right page.</Text>
        </View>
    )
}

export function FacingPages(): PdfElement {
    return (
        <Document title="Facing pages" lang="en">
            <Page
                size={size}
                className="bg-teal-50 py-[8mm] pr-[6mm] pl-[16mm] text-[9pt]"
                mirrorMargins
                header={<Header side="right" />}
                even={{ header: <Header side="left" /> }}
                last={{ footer: <Text className="mt-2">Last page</Text> }}
                footer={<Footer />}
            >
                <Chapter title="Chapter 1" />
                <Chapter title="Chapter 2" />
                <Table className="mt-2" repeatHeader>
                    <Row header className="border-b font-bold">
                        <Cell>Item</Cell>
                        <Cell>Page</Cell>
                    </Row>
                    <Row>
                        <Cell>First row</Cell>
                        <Cell>right</Cell>
                    </Row>
                    <Row className="break-before-right">
                        <Cell>Second row</Cell>
                        <Cell>right</Cell>
                    </Row>
                </Table>
            </Page>
            <Page
                size={size}
                className="break-before-right p-[8mm] text-[9pt]"
                footer={<Footer />}
            >
                <Text role="h1" className="text-[14pt] font-bold">
                    Appendix
                </Text>
                <Text>The blank page before it belongs to the chapters.</Text>
            </Page>
        </Document>
    )
}
