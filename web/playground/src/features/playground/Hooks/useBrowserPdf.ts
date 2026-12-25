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
        async function prepare(
            source: Uint8Array,
            formValues: Readonly<Record<string, string>>,
        ) {
            const doc = await openPdf(source, { signal })
            try {
                const blob = await doc.getPdfBlob({
                    formValues,
                    signal,
                })
                if (signal.aborted) return
                url = URL.createObjectURL(blob)
                setSnapshot({ pdf: source, values: formValues, url })
            } finally {
                doc.close()
            }
        }
        void prepare(pdf, values).catch(() => {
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
