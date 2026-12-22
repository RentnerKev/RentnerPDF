import { createFileRoute } from '@tanstack/react-router'
import { InvoiceViewer } from '../features/invoice-viewer/index.tsx'

function XRechnungPage() {
    return <InvoiceViewer source="/xrechnung.xml" locale="de" />
}

export const Route = createFileRoute('/xrechnung')({ component: XRechnungPage })
