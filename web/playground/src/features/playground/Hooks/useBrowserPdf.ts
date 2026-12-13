import { openPdf, type PdfFormValues } from '@rentnerkev/pdf/viewer'
import { useEffect, useState } from 'react'

// Only export when switching previews. The live viewer keeps its edits and
// reading position while the browser displays a snapshot.
export function useBrowserPdf(pdf?: Uint8Array, values?: PdfFormValues) {
    const [snapshot, setSnapshot] = useState<{
        pdf: Uint8Array
        values: PdfFormValues
        url?: string
        error?: string
    }>()
    useEffect(() => {
        if (!pdf || !values) {
            setSnapshot(undefined)
            return
        }
        const controller = new AbortController()
        const { signal } = controller
        let url: string | undefined
        const prepare = async () => {
            const doc = await openPdf(pdf, { signal })
            try {
                const blob = await doc.getPdfBlob({
                    formValues: values,
                    signal,
                })
                if (signal.aborted) return
                url = URL.createObjectURL(blob)
                setSnapshot({ pdf, values, url })
            } finally {
                doc.close()
            }
        }
        void prepare().catch(() => {
            if (!signal.aborted)
                setSnapshot({
                    pdf,
                    values,
                    error: 'Could not preview the filled PDF. Your edits are still available in RentnerPDF.',
                })
        })
        return () => {
            controller.abort()
            if (url) URL.revokeObjectURL(url)
        }
    }, [pdf, values])
    return snapshot && snapshot.pdf === pdf && snapshot.values === values
        ? snapshot
        : undefined
}
