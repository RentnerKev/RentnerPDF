import { createFileRoute } from '@tanstack/react-router'
import { invoiceOutline } from '../pdf/outline.tsx'

// A client page that evaluates PDF components from the package root; the
// consumer check verifies that its bundle gets neither the engine nor its
// files.
function Outline() {
    const outline = invoiceOutline('RE-2026-0042')
    return (
        <main className="p-8 text-sm">
            <h1 className="text-brand">{outline.meta?.title}</h1>
            <p>{outline.pages.length} Seite(n)</p>
        </main>
    )
}

export const Route = createFileRoute('/outline')({ component: Outline })
