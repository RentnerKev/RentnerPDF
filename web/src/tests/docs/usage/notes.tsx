// Snippet of docs/usage.md: notes.
import { createEngine, Document, Page } from '@rentnerkev/pdf'

// #region notes
import { Note, Text, View } from '@rentnerkev/pdf'

const offer = (
    <View className="rounded border p-4">
        <Note title="Accounting" color="#fda4af">
            The VAT ID is missing.
        </Note>
        <Text>
            Delivery in week 7
            <Note title="Sales" date="2026-12-30">
                Does the customer know this date?
            </Note>
            , free of charge
        </Text>
    </View>
)
// #endregion notes

const engine = await createEngine()
const result = await engine.renderDetailed(
    <Document>
        <Page className="p-page">{offer}</Page>
    </Document>,
)

export { result }
