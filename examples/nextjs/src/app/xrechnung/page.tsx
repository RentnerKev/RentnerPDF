'use client'

import dynamic from 'next/dynamic'

const InvoiceViewer = dynamic(() => import('@/features/invoice-viewer'), {
    ssr: false,
})

export default function XRechnungPage() {
    return <InvoiceViewer source="/xrechnung.xml" locale="de" />
}
