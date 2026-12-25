import { useCallback, useId, useMemo, useState } from 'react'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import type { ViewerText } from '../../PdfViewer/Types/viewer-language.types.ts'
import { invoiceViewModel } from '../invoice-view-model.ts'
import type {
    InvoiceSectionKey,
    InvoiceViewLogicResult,
} from '../Types/invoice-view.types.ts'

const sections: readonly InvoiceSectionKey[] = [
    'document',
    'parties',
    'delivery',
    'references',
    'lines',
    'allowanceCharges',
    'taxBreakdown',
    'totals',
    'payment',
    'notes',
]

const noLines: ReadonlySet<number> = new Set()

export function useInvoiceViewLogic(
    invoice: XmlInvoice,
    text: ViewerText,
): InvoiceViewLogicResult {
    const id = useId()
    // An invoice with many lines formats them once.
    const view = useMemo(() => invoiceViewModel(invoice, text), [invoice, text])
    const headingIds = useMemo(
        () =>
            Object.fromEntries(
                sections.map((section) => [section, `${id}${section}`]),
            ) as Record<InvoiceSectionKey, string>,
        [id],
    )
    const [original, setOriginal] = useState(false)
    // Open details belong to the invoice they were opened in.
    const [opened, setOpened] = useState<{
        readonly invoice: XmlInvoice
        readonly lines: ReadonlySet<number>
    }>()
    const expandedLines = opened?.invoice === invoice ? opened.lines : noLines

    const handleOriginalToggle = useCallback(() => {
        setOriginal((current) => !current)
    }, [])

    const handleLineToggle = useCallback(
        (index: number) => {
            setOpened((current) => {
                const lines = new Set(
                    current?.invoice === invoice ? current.lines : noLines,
                )
                if (!lines.delete(index)) lines.add(index)
                return { invoice, lines }
            })
        },
        [invoice],
    )

    return {
        state: { view, original, expandedLines, headingIds },
        handler: { handleOriginalToggle, handleLineToggle },
    }
}
