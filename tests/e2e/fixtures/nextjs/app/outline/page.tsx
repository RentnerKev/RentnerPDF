'use client'

import { useState } from 'react'
import { invoiceOutline } from '../../pdf/outline'

// Client-safe exports of the package root in a client component: the
// consumer check verifies that the browser still gets no part of the engine.
export default function Outline() {
    const [outline] = useState(() => invoiceOutline('RE-2026-0042'))
    return (
        <main>
            <h1>{outline.meta?.title}</h1>
            <p>{outline.pages.length} page(s)</p>
        </main>
    )
}
