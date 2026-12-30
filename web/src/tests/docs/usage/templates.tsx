// Snippets of docs/usage.md: page templates and placeholders.
import { readFile } from 'node:fs/promises'
import { createEngine, Document } from '@rentnerkev/pdf'

const chapters = ['Summary', 'Results', 'Outlook'].map((title) => (
    <>
        <Text role="h1" marker="chapter" className="text-xl font-bold">
            {title}
        </Text>
        <Text className="mb-4">{'Placeholder text. '.repeat(120)}</Text>
    </>
))

// #region templates
import {
    Footer,
    Header,
    Marker,
    Page,
    PageNumber,
    Text,
    TotalPages,
} from '@rentnerkev/pdf'

const stationery = await readFile('letterhead.pdf')

const report = (
    <Page
        size="A4"
        className="px-[20mm] pt-[45mm] pb-[15mm]"
        letterhead={{ src: stationery }}
        last={{ letterhead: null }}
    >
        <Header on="first" />
        <Header className="mb-[8mm] border-b pb-1 text-xs text-gray-500">
            <Text>
                <Marker name="chapter" />
            </Text>
        </Header>

        {chapters}

        <Footer className="mt-[6mm] text-right text-xs">
            <Text>
                Page <PageNumber /> of <TotalPages />
            </Text>
        </Footer>
        <Footer on="even" className="mt-[6mm] text-xs">
            <Text>
                Page <PageNumber />
            </Text>
        </Footer>
    </Page>
)
// #endregion templates

// #region region-props
const letter = (
    <Page
        size="A4"
        className="p-page"
        header={<Text className="mb-[8mm]">Example Ltd</Text>}
        first={{ header: null }}
    >
        {chapters}
    </Page>
)
// #endregion region-props

// #region numbering
const preface = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1, format: 'lower-roman' }}
    >
        <Text>Preface</Text>
        <Footer className="text-center text-xs">
            <Text>
                <PageNumber />
            </Text>
        </Footer>
    </Page>
)
const body = (
    <Page size="A4" className="p-page" numbering={{ start: 1 }}>
        {chapters}
        <Footer className="text-center text-xs">
            <Text>
                <PageNumber /> / <TotalPages scope="section" />
            </Text>
        </Footer>
    </Page>
)
// #endregion numbering

// #region watermark
const draft = (
    <Page size="A4" className="p-page">
        <Header>
            <Text className="absolute inset-x-0 top-[100mm] -rotate-45 text-center text-[96pt] font-bold text-gray-200">
                DRAFT
            </Text>
        </Header>
        {chapters}
    </Page>
)
// #endregion watermark

// #region contents
import { PageReference, TocEntry, View } from '@rentnerkev/pdf'

const parts = [
    { id: 'delivery', title: 'Delivery' },
    { id: 'payment', title: 'Payment' },
]

const terms = (
    <Page size="A4" className="p-page">
        <Text role="h1">Contents</Text>
        <View role="toc">
            {parts.map(({ id, title }) => (
                <TocEntry target={id} label={title} />
            ))}
        </View>
        {parts.map(({ id, title }) => (
            <View className="break-before-page">
                <Text role="h1" id={id}>
                    {title}
                </Text>
                <Text>
                    Invoices are explained on page{' '}
                    <PageReference target="payment" />.
                </Text>
            </View>
        ))}
    </Page>
)
// #endregion contents

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document title="Report">
        {preface}
        {body}
        {report}
        {letter}
        {draft}
        {terms}
    </Document>,
)

export { result }
