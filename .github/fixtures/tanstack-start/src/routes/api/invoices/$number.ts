import { createFileRoute } from '@tanstack/react-router'
import { invoicePdfResponse } from '../../../server/invoice-pdf.ts'

export const Route = createFileRoute('/api/invoices/$number')({
    server: {
        handlers: {
            GET: ({ params }) => invoicePdfResponse(params.number),
        },
    },
})
