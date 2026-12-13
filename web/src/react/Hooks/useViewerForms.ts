import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type {
    PdfFormField,
    PdfFormValues,
    PdfViewerDocument,
} from '../../viewer/core.ts'

export interface ViewerForms {
    readonly values: PdfFormValues
    readonly change: (field: PdfFormField, value: string) => void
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
    const valuesRef = useRef(values)
    const callbackRef = useRef(onFormChange)
    useLayoutEffect(() => {
        valuesRef.current = values
    }, [values])
    useLayoutEffect(() => {
        callbackRef.current = onFormChange
    }, [onFormChange])

    const change = useCallback(
        (field: PdfFormField, value: string) => {
            if (!pdf || pdf.isEncrypted || field.readOnly || field.password)
                return
            const next = { ...valuesRef.current, [field.name]: value }
            if (value === field.value) delete next[field.name]
            Object.freeze(next)
            valuesRef.current = next
            setEdits({ pdf, values: next })
            callbackRef.current?.(next)
        },
        [pdf],
    )

    return useMemo(() => ({ values, change }), [values, change])
}
