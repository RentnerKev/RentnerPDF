import { Document, Page, Text } from '@rentnerkev/pdf'
import { Total } from './components/Total'

// An application's own document file: the playground's development server
// previews it in the end-to-end tests (`--file`).
export default (
    <Document title="Invoice">
        <Page size="A5">
            <Text className="text-xl font-bold">Invoice</Text>
            <Total amount={120} />
        </Page>
    </Document>
)
