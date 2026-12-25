import type { PdfPreviewElement } from '@rentnerkev/pdf/react'
import { useRef, useState } from 'react'
import type { InvoiceDraft } from '../../../pdf/invoice-draft.ts'
import type { InvoiceEditorLogicResult } from '../Types/invoice-editor.types.ts'

const sampleDraft: InvoiceDraft = {
    number: '2026-001',
    customer: 'Example Ltd, 1 Sample Street, Sample Town',
    items: [
        { description: 'Server maintenance', quantity: 1, unitCents: 48_000 },
        { description: 'Workstation setup', quantity: 3, unitCents: 9_500 },
    ],
}

export function useInvoiceEditorLogic(): InvoiceEditorLogicResult {
    const [draft, setDraft] = useState(sampleDraft)
    const form = useRef<HTMLFormElement>(null)

    function handleChange(change: Partial<InvoiceDraft>) {
        return setDraft((current) => ({ ...current, ...change }))
    }

    function handleItemChange(
        index: number,
        change: Partial<InvoiceDraft['items'][number]>,
    ) {
        return setDraft((current) => ({
            ...current,
            items: current.items.map((item, position) =>
                position === index ? { ...item, ...change } : item,
            ),
        }))
    }

    function handleAddItem() {
        return setDraft((current) => ({
            ...current,
            items: [
                ...current.items,
                { description: 'New item', quantity: 1, unitCents: 0 },
            ],
        }))
    }

    // The ids of the document are the names of the form fields.
    function handleElementClick({ id = '' }: PdfPreviewElement) {
        const field = form.current?.elements.namedItem(id)
        if (field instanceof HTMLInputElement) field.focus()
    }

    return {
        state: { draft },
        handler: {
            handleChange,
            handleItemChange,
            handleAddItem,
            handleElementClick,
        },
        refs: { form },
    }
}
