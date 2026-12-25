import type { ChangeEvent } from 'react'
import { useState } from 'react'
import {
    brokenDocument,
    type Draft,
    invoiceDocument,
} from '../../pdf/invoice.tsx'

const initialDraft: Draft = {
    number: 'RE-2026-0042',
    customer: 'Example Ltd',
    // Two pages.
    items: 60,
    // Long enough for a newer draft to cancel the evaluation.
    loadMs: 300,
}

/** The draft the preview shows and the switches the tests flip. */
export function usePreviewLogic() {
    const [draft, setDraft] = useState(initialDraft)
    const [visible, setVisible] = useState(true)
    const [mounted, setMounted] = useState(true)
    const [broken, setBroken] = useState(false)

    const document = broken ? brokenDocument() : invoiceDocument(draft)

    const changeCustomer = (event: ChangeEvent<HTMLInputElement>): void => {
        const customer = event.target.value
        setDraft((current) => ({ ...current, customer }))
    }
    const changeItems = (event: ChangeEvent<HTMLInputElement>): void => {
        const items = Math.max(1, Number(event.target.value) || 1)
        setDraft((current) => ({ ...current, items }))
    }

    return {
        state: { draft, document, visible, mounted, broken },
        handler: {
            changeCustomer,
            changeItems,
            toggleVisible: () => setVisible((current) => !current),
            toggleMounted: () => setMounted((current) => !current),
            toggleBroken: () => setBroken((current) => !current),
        },
    }
}
