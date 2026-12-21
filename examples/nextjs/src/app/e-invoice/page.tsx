'use client'

import dynamic from 'next/dynamic'

const InvoiceViewer = dynamic(() => import('@/features/invoice-viewer'), {
    ssr: false,
})

export default function EInvoicePage() {
    return <InvoiceViewer source="/invoice.pdf" />
}
