import { createFileRoute } from '@tanstack/react-router'
import { answers, invoicePreview } from '../../server/invoice-preview.ts'

export const Route = createFileRoute('/api/preview')({
    server: {
        handlers: {
            GET: () => Response.json(answers),
            POST: ({ request }) => invoicePreview(request),
        },
    },
})
