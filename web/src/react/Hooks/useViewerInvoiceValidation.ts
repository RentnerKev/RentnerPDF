import { useEffect, useState } from 'react'
import type { ViewerInvoiceDocument } from '../../viewer/document.ts'
import { validateDocumentInvoice } from '../../viewer/read-invoice.ts'
import type { InvoiceValidationState } from '../Components/InvoiceView/Types/invoice-validation.ts'
import type { ViewerInvoiceState } from './useViewerInvoice.ts'

const validating: InvoiceValidationState = { status: 'validating' }

/**
 * Validates the XML of the invoice that the tab shows, with the copy of the
 * reader that read it, once the reading is ready. Another document or
 * reading, or leaving the tab, stops it without an error. Undefined while
 * there is no invoice to validate.
 */
export function useViewerInvoiceValidation(
    document: ViewerInvoiceDocument,
    invoice: ViewerInvoiceState,
    onError: (error: unknown) => void,
): InvoiceValidationState | undefined {
    const [result, setResult] = useState<{
        readonly invoice: ViewerInvoiceState
        readonly validation: InvoiceValidationState
    }>()

    useEffect(() => {
        const { file } = invoice
        if (invoice.status !== 'ready' || !file) return
        const controller = new AbortController()
        const { signal } = controller
        const validate = async () => {
            try {
                const bytes = new Uint8Array(await file.xml.arrayBuffer())
                const validation = await validateDocumentInvoice(
                    document,
                    bytes,
                    signal,
                )
                if (signal.aborted) return
                setResult({
                    invoice,
                    validation: { status: 'ready', result: validation },
                })
            } catch (error) {
                if (signal.aborted) return
                setResult({ invoice, validation: { status: 'failed' } })
                onError(error)
            }
        }
        void validate()
        return () => controller.abort()
    }, [document, invoice, onError])

    if (invoice.status !== 'ready') return undefined
    // A validation belongs to the reading it was made of.
    return result?.invoice === invoice ? result.validation : validating
}
