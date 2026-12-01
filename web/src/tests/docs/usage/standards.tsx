// Snippets of docs/usage.md: PDF/A and attachments.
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

const result = await (await createEngine()).renderDetailed(archived)

export { result }
