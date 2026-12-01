// Snippets of docs/usage.md: the component reference. Placeholder data only.
import {
    Document,
    Keep,
    Page,
    PageBreak,
    render,
    Text,
    View,
} from '@rentnerkev/pdf'

// #region page
const pages = (
    <>
        <Page size="A4" className="p-page">
            <Text>A4 portrait with 20 mm padding (the p-page token)</Text>
        </Page>
        <Page size="A5" orientation="landscape" className="px-[15mm] py-[10mm]">
            <Text>A5 landscape</Text>
        </Page>
        <Page size={{ width: 283.46, height: 425.2 }} className="p-4">
            <Text>100 × 150 mm label (sizes in points)</Text>
        </Page>
    </>
)
// #endregion page

// #region view-text
const layout = (
    <View className="grid grid-cols-[1fr_40mm] gap-4">
        <View className="flex flex-col gap-1">
            <Text role="h2" className="text-lg font-semibold">
                Muster GmbH
            </Text>
            <Text>Musterstraße 1, 12345 Musterstadt</Text>
        </View>
        <Text className="text-right">
            {3} items, due in {14} days
        </Text>
    </View>
)
// #endregion view-text

// #region flow
const flow = (
    <>
        <Keep withNext>
            <Text role="h2" className="text-lg font-bold">
                Terms
            </Text>
        </Keep>
        <Text className="widows-3 orphans-3">Long paragraph …</Text>
        <Keep className="mt-4">
            <Text>This block moves to the next page as a whole …</Text>
            <Text>… if it does not fit on this one.</Text>
        </Keep>
        <PageBreak />
        <Text>Appendix A starts on a new page.</Text>
        <Text className="break-before-page">So does appendix B.</Text>
    </>
)
// #endregion flow

// #region document
const pdf = await render(
    <Document
        title="Invoice 2026-001"
        author="Muster GmbH"
        subject="Invoice"
        keywords={['invoice', '2026']}
        lang="de-DE"
        creator="Billing 4.2"
        creationDate="2026-12-01"
    >
        {pages}
        <Page size="A4" className="p-page">
            {layout}
            {flow}
        </Page>
    </Document>,
)
// #endregion document

export { pdf }
