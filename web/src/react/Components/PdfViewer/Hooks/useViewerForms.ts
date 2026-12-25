import { useCallback, useLayoutEffect, useMemo, useRef, useState } from 'react'
import type {
    PdfFormField,
    PdfFormValues,
    PdfViewerDocument,
} from '../../../../viewer/core.ts'

export interface ViewerForms {
    readonly values: PdfFormValues
    readonly change: (field: PdfFormField, value: string) => void
}

const empty: PdfFormValues = Object.freeze({})

export function useViewerForms(
    pdf: PdfViewerDocument | undefined,
    session: object | undefined,
    onFormChange?: (values: PdfFormValues) => void,
): ViewerForms {
    const [edits, setEdits] = useState<{
        session: object
        values: PdfFormValues
    }>()
    if (edits && edits.session !== session) setEdits(undefined)
    const values = edits && edits.session === session ? edits.values : empty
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
            if (
                !pdf ||
                !session ||
                pdf.isEncrypted ||
                field.readOnly ||
                field.password
            )
                return
            const next = { ...valuesRef.current, [field.name]: value }
            if (value === field.value) delete next[field.name]
            Object.freeze(next)
            valuesRef.current = next
            setEdits({ session, values: next })
            callbackRef.current?.(next)
        },
        [pdf, session],
    )

    return useMemo(() => ({ values, change }), [values, change])
}
