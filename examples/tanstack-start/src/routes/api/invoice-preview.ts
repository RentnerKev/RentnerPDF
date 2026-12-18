import { createFileRoute } from '@tanstack/react-router'
import { invoicePreview } from '../../server/invoice-preview.ts'

// In your app, check the session and limit the rate of requests here.
export const Route = createFileRoute('/api/invoice-preview')({
    server: {
        handlers: {
            POST: ({ request }) => invoicePreview(request),
        },
    },
})
