import { useEffect, useMemo, useState } from 'react'
import { validateDocumentInvoice } from '../../../../viewer/read-invoice.ts'
import type { ViewerInvoiceDocument } from '../../../../viewer/Types/document.types.ts'
import type {
    InvoiceValidationOutcome,
    InvoiceValidationState,
} from '../../InvoiceView/Types/invoice-validation.types.ts'
import type { ViewerInvoiceState } from '../Types/viewer.types.ts'

const validating: InvoiceValidationState = { status: 'validating' }

/**
 * Validates the XML of the invoice that the tab shows, with the copy of the
 * reader that read it, once the reading is ready. Another document or
 * reading, or leaving the tab, stops it without an error. Undefined while
 * there is no invoice to validate. A result keeps the file it checked and
 * `pdfName`, which name its report.
 */
export function useViewerInvoiceValidation(
    document: ViewerInvoiceDocument,
    invoice: ViewerInvoiceState,
    onError: (error: unknown) => void,
    pdfName?: string,
): InvoiceValidationState | undefined {
    const [outcome, setOutcome] = useState<{
        readonly invoice: ViewerInvoiceState
        readonly validation: InvoiceValidationOutcome
    }>()

    useEffect(() => {
        const { file } = invoice
        if (invoice.status !== 'ready' || !file) return
        const controller = new AbortController()
        const { signal } = controller
        async function validate(xml: Blob) {
            try {
                const bytes = new Uint8Array(await xml.arrayBuffer())
                const result = await validateDocumentInvoice(
                    document,
                    bytes,
                    signal,
                )
                if (signal.aborted) return
                setOutcome({ invoice, validation: { status: 'ready', result } })
            } catch (error) {
                if (signal.aborted) return
                setOutcome({ invoice, validation: { status: 'failed' } })
                onError(error)
            }
        }
        void validate(file.xml)
        return () => controller.abort()
    }, [document, invoice, onError])

    // A validation belongs to the reading it was made of.
    const validation =
        outcome?.invoice === invoice ? outcome.validation : undefined
    const { file } = invoice
    return useMemo((): InvoiceValidationState | undefined => {
        // A result comes only for a reading with its file.
        if (invoice.status !== 'ready' || !file) return undefined
        if (validation?.status !== 'ready') return validation ?? validating
        return { ...validation, file, pdfName }
    }, [invoice.status, validation, file, pdfName])
}
