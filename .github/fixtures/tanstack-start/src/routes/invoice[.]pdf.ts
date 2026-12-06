import { createFileRoute } from '@tanstack/react-router'
import { invoicePdfResponse } from '../server/invoice-pdf.ts'

export const Route = createFileRoute('/invoice.pdf')({
    server: {
        handlers: {
            GET: ({ request }) =>
                invoicePdfResponse(
                    'RE-2026-0042',
                    new URL(request.url).searchParams.get('backend') === 'wasm'
                        ? 'wasm'
                        : 'auto',
                ),
        },
    },
})
