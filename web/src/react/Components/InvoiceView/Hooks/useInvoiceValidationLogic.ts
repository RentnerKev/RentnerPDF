import { useCallback, useId, useMemo } from 'react'
import { createXmlInvoiceReport } from '../../../../invoice/xml-invoice-report.ts'
import { downloadBlob } from '../../PdfViewer/viewer-files.ts'
import {
    findingGroups,
    reportNameOf,
    uncheckedPart,
    validationDetails,
    validationVerdict,
} from '../invoice-validation.ts'
import type {
    InvoiceValidationLogicResult,
    InvoiceValidationProps,
} from '../Types/invoice-validation.types.ts'

const none: readonly never[] = []

/** A button of the view: its document or shadow root holds the headings. */
interface ViewNode {
    getRootNode(): {
        readonly getElementById?: (id: string) => { focus(): void } | null
    }
}

export function useInvoiceValidationLogic({
    part: { text },
    validation,
    view,
    headingIds,
    onError,
}: Pick<
    InvoiceValidationProps,
    'part' | 'validation' | 'view' | 'headingIds' | 'onError'
>): InvoiceValidationLogicResult {
    const headingId = useId()
    const result = validation.status === 'ready' ? validation.result : undefined
    const report =
        result?.status === 'valid' || result?.status === 'invalid'
            ? result
            : undefined
    const { verdict, summary } = validationVerdict(text, validation)
    // A list of up to 1,000 findings is grouped once per result.
    const groups = useMemo(
        () => (report ? findingGroups(text, report, view, headingIds) : none),
        [text, report, view, headingIds],
    )
    const details = useMemo(
        () => (result ? validationDetails(text, result) : none),
        [text, result],
    )
    const unchecked = useMemo(
        () =>
            report?.unchecked.map((entry) => uncheckedPart(text, entry)) ??
            none,
        [text, report],
    )

    const handleShowSection = useCallback(
        (event: { readonly currentTarget: unknown }, id: string) => {
            // The view may sit in a shadow root: look for the heading there.
            const button = event.currentTarget as ViewNode
            button.getRootNode().getElementById?.(id)?.focus()
        },
        [],
    )

    const handleDownloadReport = useCallback(() => {
        if (validation.status !== 'ready') return
        const { file, pdfName, result: checked } = validation
        async function download() {
            try {
                const json = await createXmlInvoiceReport(
                    checked,
                    new Uint8Array(await file.xml.arrayBuffer()),
                    { fileName: file.name },
                )
                downloadBlob(
                    new Blob([`${JSON.stringify(json, null, 2)}\n`], {
                        type: 'application/json',
                    }),
                    reportNameOf(pdfName ?? file.name),
                )
            } catch (error) {
                onError(error)
            }
        }
        void download()
    }, [validation, onError])

    return {
        state: {
            headingId,
            verdict,
            summary,
            details,
            unchecked,
            isTruncated: report?.truncated ?? false,
            groups,
            canDownloadReport: result !== undefined,
        },
        handler: { handleShowSection, handleDownloadReport },
    }
}
