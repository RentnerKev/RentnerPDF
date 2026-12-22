import { PdfViewer, viewerGerman } from '@rentnerkev/pdf/viewer'

// A Factur-X or ZUGFeRD PDF opens with its Invoice tab beside the pages; an
// invoice XML file, such as an XRechnung, shows the invoice in their place.
// The texts and formats are English, or German with `viewerGerman`.
export default function InvoiceViewer({
    source,
    locale = 'en',
}: {
    source: string
    locale?: 'en' | 'de'
}) {
    return (
        <PdfViewer
            source={source}
            language={locale === 'de' ? viewerGerman : undefined}
            toolbar={{ invoice: true }}
            sidebar="invoice"
            className="h-full w-full"
        />
    )
}
