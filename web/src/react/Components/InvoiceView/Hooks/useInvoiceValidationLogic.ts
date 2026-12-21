import { useCallback, useId, useMemo } from 'react'
import { createXmlInvoiceReport } from '../../../../invoice/xml-invoice-report.ts'
import { downloadBlob } from '../../../viewer-files.ts'
import {
    findingGroups,
    reportNameOf,
    validationDetails,
    validationVerdict,
} from '../invoice-validation.ts'
import type {
    InvoiceValidationLogicResult,
    InvoiceValidationProps,
} from '../Types/invoice-validation.ts'

const none: readonly never[] = []

/** A button of the view: its document or shadow root holds the headings. */
interface ViewNode {
    getRootNode(): {
        readonly getElementById?: (id: string) => { focus(): void } | null
    }
}

export function useInvoiceValidationLogic({
    validation,
    view,
    headingIds,
    onError,
}: Pick<
    InvoiceValidationProps,
    'validation' | 'view' | 'headingIds' | 'onError'
>): InvoiceValidationLogicResult {
    const headingId = useId()
    const result = validation.status === 'ready' ? validation.result : undefined
    const report =
        result?.status === 'valid' || result?.status === 'invalid'
            ? result
            : undefined
    const { verdict, summary } = validationVerdict(validation)
    // A list of up to 1,000 findings is grouped once per result.
    const groups = useMemo(
        () => (report ? findingGroups(report, view, headingIds) : none),
        [report, view, headingIds],
    )
    const details = useMemo(
        () => (result ? validationDetails(result) : none),
        [result],
    )
    const unchecked = useMemo(
        () => report?.unchecked.map(({ message }) => message) ?? none,
        [report],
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
        const { file, pdfName } = validation
        const download = async () => {
            try {
                const json = await createXmlInvoiceReport(
                    validation.result,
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
