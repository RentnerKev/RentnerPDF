import { createFileRoute } from '@tanstack/react-router'
import { InvoiceViewer } from '../features/invoice-viewer/index.tsx'

function EInvoicePage() {
    return <InvoiceViewer source="/invoice.pdf" />
}

export const Route = createFileRoute('/e-invoice')({ component: EInvoicePage })
