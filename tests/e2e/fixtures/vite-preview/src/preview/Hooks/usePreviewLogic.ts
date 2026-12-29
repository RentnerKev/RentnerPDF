import type { ChangeEvent } from 'react'
import { useState } from 'react'
import { errorText } from '../error-text.ts'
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

/** `?broken` starts with the document that fails. */
const startsBroken = new URLSearchParams(location.search).has('broken')

/** The draft the preview shows and the switches the tests flip. */
export function usePreviewLogic() {
    const [draft, setDraft] = useState(initialDraft)
    const [visible, setVisible] = useState(true)
    const [mounted, setMounted] = useState(true)
    const [broken, setBroken] = useState(startsBroken)
    const [errors, setErrors] = useState<readonly string[]>([])

    const document = broken ? brokenDocument() : invoiceDocument(draft)

    function changeCustomer(event: ChangeEvent<HTMLInputElement>): void {
        const customer = event.target.value
        setDraft((current) => ({ ...current, customer }))
    }
    function changeItems(event: ChangeEvent<HTMLInputElement>): void {
        const items = Math.max(1, Number(event.target.value) || 1)
        setDraft((current) => ({ ...current, items }))
    }

    return {
        state: { draft, document, visible, mounted, broken, errors },
        handler: {
            changeCustomer,
            changeItems,
            toggleVisible: () => setVisible((current) => !current),
            toggleMounted: () => setMounted((current) => !current),
            toggleBroken: () => setBroken((current) => !current),
            reportError: (error: unknown) =>
                setErrors((current) => [...current, errorText(error)]),
        },
    }
}
