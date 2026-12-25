import { createFileRoute } from '@tanstack/react-router'
import { cn } from '../lib/cn.ts'
import { getInvoicePdf } from '../server/invoice-functions.ts'

// The page imports a server function and `cn()`; the consumer check
// verifies that the client bundle gets neither the engine nor its addon.
async function openInvoice() {
    const response = await getInvoicePdf({ data: 'RE-2026-0042' })
    const url = URL.createObjectURL(await response.blob())
    window.open(url, '_blank', 'noopener')
}

function Home() {
    return (
        <main className={cn('p-4 text-sm', 'p-8')}>
            <a className="text-brand underline" href="/invoice.pdf">
                Rechnung als PDF
            </a>
            <button
                type="button"
                className="ml-4 text-brand"
                onClick={openInvoice}
            >
                Über die Server-Funktion öffnen
            </button>
        </main>
    )
}

export const Route = createFileRoute('/')({ component: Home })
