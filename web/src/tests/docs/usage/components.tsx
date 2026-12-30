// Snippets of docs/usage.md: the component reference. Placeholder data only.
import {
    Document,
    Keep,
    Link,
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
        <Page size={{ width: '100mm', height: '150mm' }} className="p-4">
            <Text>100 × 150 mm label</Text>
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

// #region inline-text
const paymentNote = (
    <Text className="w-[180pt] text-sm">
        Your payment is due in{' '}
        <Text
            role="strong"
            className="bg-yellow-100"
            style={{ fontWeight: 700 }}
        >
            14 days
        </Text>
        . Include the reference{' '}
        <Text role="code" style={{ color: '#334155', fontSize: 10 }}>
            INV-2026-001
        </Text>
        {' with your transfer. For details, read the '}
        <Link
            src="https://example.com/payment-terms"
            className="text-blue-700 underline"
        >
            payment terms for international bank transfers
        </Link>
        .
    </Text>
)
// #endregion inline-text

// #region inline-boxes
const orderState = (
    <Text>
        Order 1042 is{' '}
        <Text className="rounded-full bg-green-100 px-1.5 text-xs text-green-800">
            Paid
        </Text>
        . Press{' '}
        <Text
            role="code"
            className="rounded border border-b-2 border-slate-400 px-1"
        >
            Ctrl
        </Text>{' '}
        + P to print it.
    </Text>
)
// #endregion inline-boxes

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

// #region columns
const terms = (
    <View className="columns-2 gap-[6mm] text-justify text-[8pt] hyphens-auto">
        <Text role="h2" className="font-bold keep-with-next">
            1. Scope
        </Text>
        <Text className="mb-2">These terms apply to every order …</Text>
        <Text role="h2" className="font-bold keep-with-next">
            2. Prices
        </Text>
        <Text>Prices are net prices in euros …</Text>
    </View>
)
// #endregion columns

// #region lists
const instructions = (
    <View role="list" className="list-decimal space-y-1 pl-6">
        <Text role="listitem">Remove the cover.</Text>
        <View role="listitem">
            <Text>Clean these parts:</Text>
            <View role="list" className="list-disc pl-5 marker:text-sky-700">
                <Text role="listitem">the filter</Text>
                <Text role="listitem">the valve</Text>
            </View>
        </View>
        <Text role="listitem">Close the cover.</Text>
    </View>
)
// #endregion lists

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
            {terms}
            {instructions}
            {paymentNote}
            {orderState}
        </Page>
    </Document>,
)
// #endregion document

// #region initial-view
const manual = (
    <Document
        title="Manual"
        initialView={{
            zoom: 'page-width',
            layout: 'spread-after-cover',
            sidebar: 'outline',
        }}
    >
        <Page className="p-page">
            <Text role="h1">Getting started</Text>
        </Page>
        <Page className="p-page">
            <Text role="h1">Settings</Text>
        </Page>
    </Document>
)
// #endregion initial-view

export const manualPdf = await render(manual)

export { pdf }
