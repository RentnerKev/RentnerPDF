import { useCallback, useEffect, useId, useState } from 'react'
import type { XmlInvoice } from '../../../../invoice/Types/xml-invoice.types.ts'
import type { PdfTextRun, PdfViewerDocument } from '../../../../viewer/core.ts'
import { emptyAnnotations } from '../../PdfViewer/Hooks/useViewerAnnotations.ts'
import type { ViewerText } from '../../PdfViewer/Types/viewer-language.types.ts'
import type {
    InvoiceComparison,
    InvoiceComparisonLogicResult,
    InvoiceComparisonProps,
    InvoiceComparisonState,
    InvoiceComparisonStatus,
    InvoiceJump,
} from '../Types/invoice-comparison.types.ts'

const reading: InvoiceComparisonState = { status: 'reading' }

/** How many values have each status, such as `1 different, 9 matching`. */
function summaryOf(text: ViewerText, { fields }: InvoiceComparison): string {
    function count(status: InvoiceComparisonStatus) {
        return fields.filter((field) => field.status === status).length
    }
    const different = count('different')
    const unclear = count('unclear')
    const missing = count('missing')
    const matching = count('match')
    return [
        different &&
            text('differentValues', `${different} different`, different),
        unclear && text('unclearValues', `${unclear} not comparable`, unclear),
        missing && text('missingValues', `${missing} not found`, missing),
        matching && text('matchingValues', `${matching} matching`, matching),
    ]
        .filter(Boolean)
        .join(', ')
}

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

export function useInvoiceComparisonLogic({
    part: { text },
    invoice,
    pages: { document, goToPage, onMarks, onError },
}: Pick<
    InvoiceComparisonProps,
    'part' | 'invoice' | 'pages'
>): InvoiceComparisonLogicResult {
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
        async function compare() {
            try {
                // The matching code comes while the pages are read.
                const [pages, { comparePageRuns }] = await Promise.all([
                    readPages(document, signal, onError),
                    import('../invoice-comparison.ts'),
                ])
                if (signal.aborted) return
                setResult({
                    document,
                    invoice,
                    comparison: {
                        status: 'ready',
                        result: comparePageRuns(invoice, pages),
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

    const summary =
        comparison.status === 'ready'
            ? summaryOf(text, comparison.result)
            : comparison.status === 'reading'
              ? text('comparisonReading', 'Reading the text of the pages…')
              : text(
                    'comparisonFailed',
                    'Could not read the text of the pages.',
                )

    return {
        state: { comparison, summary, headingId },
        handler: { handleJump },
    }
}
