import { createFileRoute } from '@tanstack/react-router'
import { checkedInvoicePdf } from '../server/invoice-pdf.ts'

export const Route = createFileRoute('/invoice.pdf')({
    server: {
        handlers: {
            GET: ({ request }) =>
                checkedInvoicePdf(
                    'RE-2026-0042',
                    new URL(request.url).searchParams.get('backend') === 'wasm'
                        ? 'wasm'
                        : 'auto',
                ),
        },
    },
})
