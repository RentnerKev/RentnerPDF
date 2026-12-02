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
import { Marker, Page, PageNumber, Text, TotalPages } from '@rentnerkev/pdf'

const stationery = await readFile('letterhead.pdf')

const report = (
    <Page
        size="A4"
        className="px-[20mm] pt-[45mm] pb-[15mm]"
        letterhead={{ src: stationery }}
        header={
            <Text className="border-b pb-1 text-xs text-gray-500">
                <Marker name="chapter" />
            </Text>
        }
        footer={
            <Text className="text-right text-xs">
                Page <PageNumber /> of <TotalPages />
            </Text>
        }
        first={{ header: null }}
        even={{
            footer: (
                <Text className="text-xs">
                    Page <PageNumber />
                </Text>
            ),
        }}
        last={{ letterhead: null }}
    >
        {chapters}
    </Page>
)
// #endregion templates

// #region numbering
const preface = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1, format: 'lower-roman' }}
        footer={
            <Text className="text-center text-xs">
                <PageNumber />
            </Text>
        }
    >
        <Text>Preface</Text>
    </Page>
)
const body = (
    <Page
        size="A4"
        className="p-page"
        numbering={{ start: 1 }}
        footer={
            <Text className="text-center text-xs">
                <PageNumber /> / <TotalPages scope="section" />
            </Text>
        }
    >
        {chapters}
    </Page>
)
// #endregion numbering

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document title="Report">
        {preface}
        {body}
        {report}
    </Document>,
)

export { result }
