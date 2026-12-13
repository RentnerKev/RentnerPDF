import { useState } from 'react'
import type {
    PdfFormField,
    PdfFormValues,
    PdfViewerDocument,
} from '../../viewer/core.ts'

export interface ViewerForms {
    readonly values: PdfFormValues
    change(field: PdfFormField, value: string): void
}

const empty: PdfFormValues = Object.freeze({})

export function useViewerForms(
    pdf: PdfViewerDocument | undefined,
    onFormChange?: (values: PdfFormValues) => void,
): ViewerForms {
    const [edits, setEdits] = useState<{
        pdf: PdfViewerDocument
        values: PdfFormValues
    }>()
    if (edits && edits.pdf !== pdf) setEdits(undefined)
    const values = edits && edits.pdf === pdf ? edits.values : empty
    return {
        values,
        change(field, value) {
            if (!pdf || pdf.isEncrypted || field.readOnly || field.password)
                return
            const next = { ...values, [field.name]: value }
            if (value === field.value) delete next[field.name]
            Object.freeze(next)
            setEdits({ pdf, values: next })
            onFormChange?.(next)
        },
    }
}
