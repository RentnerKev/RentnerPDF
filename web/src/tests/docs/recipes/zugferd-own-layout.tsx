// The ZUGFeRD recipe shows a page with a logo and own colors, and one of the
// single invoice components.
import { InvoiceDocument } from '@rentnerkev/pdf'

// #region own-layout
import {
    Document,
    file,
    type Invoice,
    InvoiceDate,
    InvoiceLines,
    InvoiceNotes,
    InvoiceParty,
    InvoicePaymentTerms,
    InvoiceTitle,
    InvoiceTotals,
    Page,
    Text,
    View,
} from '@rentnerkev/pdf'

export function OwnInvoice({ invoice }: { readonly invoice: Invoice }) {
    return (
        <Document
            title={`Rechnung ${invoice.number}`}
            lang="de-DE"
            eInvoice={invoice}
        >
            <Page
                size="A4"
                letterhead={file('letterhead.pdf')}
                className="px-[20mm] pt-[35mm] pb-[25mm] text-[10pt]"
            >
                <InvoiceParty party="seller" className="mb-2" />
                <InvoiceParty party="buyer" />
                <InvoiceTitle className="mt-4 text-lg font-bold" />
                <View className="flex flex-row gap-2">
                    <Text>Rechnungsdatum</Text>
                    <InvoiceDate />
                </View>
                <Text className="mb-4">
                    Ihre Referenz {invoice.buyerReference}
                </Text>
                <InvoiceLines />
                <InvoiceTotals className="mt-2 ml-auto w-[80mm]" />
                <InvoicePaymentTerms className="mt-4" />
                <InvoiceNotes />
            </Page>
        </Document>
    )
}
// #endregion own-layout

export function invoiceWithLogo(invoice: Invoice) {
    return (
        // #region logo
        <InvoiceDocument
            invoice={invoice}
            logo={file('logo.svg')}
            outro="Mit freundlichen Grüßen"
            classNames={{
                title: 'text-teal-700',
                header: 'bg-teal-700 text-white',
            }}
        />
        // #endregion logo
    )
}
