import { useCallback, useEffect, useId, useState } from 'react'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.ts'
import type { PdfTextRun, PdfViewerDocument } from '../../../../viewer/core.ts'
import { emptyAnnotations } from '../../../Hooks/useViewerAnnotations.ts'
import type {
    InvoiceComparison,
    InvoiceComparisonLogicResult,
    InvoiceComparisonState,
    InvoiceComparisonStatus,
    InvoiceJump,
    InvoicePages,
} from '../Types/invoice-comparison.ts'

const reading: InvoiceComparisonState = { status: 'reading' }

const counted: readonly (readonly [InvoiceComparisonStatus, string])[] = [
    ['different', 'different'],
    ['unclear', 'not comparable'],
    ['missing', 'not found'],
    ['match', 'matching'],
]

/** How many values have each status, such as `1 different, 9 matching`. */
const summaryOf = ({ fields }: InvoiceComparison): string =>
    counted
        .map(([status, name]) => {
            const count = fields.filter(
                (field) => field.status === status,
            ).length
            return count ? `${count} ${name}` : ''
        })
        .filter(Boolean)
        .join(', ')

/**
 * The text runs of every page, one page at a time behind the visible ones.
 * A page that cannot be read counts as one without text.
 */
async function readPages(
    document: PdfViewerDocument,
    signal: AbortSignal,
    onError: (error: unknown) => void,
): Promise<(readonly PdfTextRun[])[]> {
    const pages: (readonly PdfTextRun[])[] = []
    let failed = false
    for (let page = 0; page < document.pageCount; page++) {
        try {
            // eslint-disable-next-line no-await-in-loop -- One background request at a time leaves the visible pages first.
            const content = await document.getPageContent(page, {
                signal,
                priority: 'background',
            })
            pages.push(content.text)
        } catch (error) {
            if (signal.aborted) throw error
            if (!failed) onError(error)
            failed = true
            pages.push([])
        }
    }
    return pages
}

export function useInvoiceComparisonLogic(
    invoice: XmlInvoice,
    { document, goToPage, onMarks, onError }: InvoicePages,
): InvoiceComparisonLogicResult {
    const headingId = useId()
    const [result, setResult] = useState<{
        readonly document: PdfViewerDocument
        readonly invoice: XmlInvoice
        readonly comparison: InvoiceComparisonState
    }>()
    // A comparison belongs to the pages and the invoice it was made of.
    const comparison =
        result?.document === document && result.invoice === invoice
            ? result.comparison
            : reading
    const marks =
        comparison.status === 'ready'
            ? comparison.result.marks
            : emptyAnnotations

    useEffect(() => {
        const controller = new AbortController()
        const { signal } = controller
        const compare = async () => {
            try {
                // The matching code comes while the pages are read.
                const [pages, { comparePageRuns }] = await Promise.all([
                    readPages(document, signal, onError),
                    import('../invoice-comparison.ts'),
                ])
                if (signal.aborted) return
                const compared = comparePageRuns(invoice, pages)
                setResult({
                    document,
                    invoice,
                    comparison: {
                        status: 'ready',
                        result: compared,
                        summary: summaryOf(compared),
                    },
                })
            } catch (error) {
                if (signal.aborted) return
                setResult({
                    document,
                    invoice,
                    comparison: { status: 'failed' },
                })
                onError(error)
            }
        }
        void compare()
        return () => controller.abort()
    }, [document, invoice, onError])

    // The marks stay on the pages while the comparison is shown.
    useEffect(() => {
        onMarks(marks)
        return () => onMarks(emptyAnnotations)
    }, [marks, onMarks])

    const handleJump = useCallback(
        ({ page, top, left }: InvoiceJump) => goToPage(page, top, left),
        [goToPage],
    )

    return { state: { comparison, headingId }, handler: { handleJump } }
}
