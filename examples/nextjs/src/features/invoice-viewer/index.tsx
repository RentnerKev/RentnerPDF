import { PdfViewer } from '@rentnerkev/pdf/viewer'

// A Factur-X or ZUGFeRD PDF opens with its Invoice tab beside the pages; an
// invoice XML file, such as an XRechnung, shows the invoice in their place.
export default function InvoiceViewer({ source }: { source: string }) {
    return (
        <PdfViewer
            source={source}
            toolbar={{ invoice: true }}
            sidebar="invoice"
            className="h-full w-full"
        />
    )
}
