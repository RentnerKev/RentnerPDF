// Snippets of docs/usage.md: PDF/A, attachments and custom XMP metadata.
import { createEngine, Document, Page, Text } from '@rentnerkev/pdf'

const csv = 'month;revenue\n2026-11;12500\n'

// #region standards
const archived = (
    <Document
        title="Annual report 2026"
        lang="en-GB"
        creationDate="2026-12-01T09:30:00+01:00" // PDF/A needs a date
        standard="pdf-a-3b"
        attachments={[
            {
                name: 'revenue.csv',
                src: csv, // bytes, or a string embedded as UTF-8
                mimeType: 'text/csv',
                description: 'Monthly revenue behind the charts',
                relationship: 'Data',
            },
        ]}
    >
        <Page className="p-page">
            <Text role="h1">Annual report 2026</Text>
        </Page>
    </Document>
)
// #endregion standards

// #region xmp
const filed = (
    <Document
        title="Letter to Beispiel AG"
        creationDate="2026-12-01T09:30:00+01:00"
        standard="pdf-a-2b"
        xmp={[
            {
                namespace: 'https://example.com/ns/archive/1.0/',
                prefix: 'archive',
                properties: [
                    {
                        name: 'recordId',
                        value: 'R-2026-0042',
                        description: 'The record in the archive',
                    },
                    {
                        name: 'retentionYears',
                        value: 10,
                        description: 'How long the letter is kept',
                    },
                ],
            },
        ]}
    >
        <Page className="p-page">
            <Text>Dear customer,</Text>
        </Page>
    </Document>
)
// #endregion xmp

const engine = await createEngine()
const result = await engine.renderDetailed(archived)
const xmpResult = await engine.renderDetailed(filed)

export { result, xmpResult }
