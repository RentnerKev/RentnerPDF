import { useLayoutEffect, useState } from 'react'

/** The URL of a PDF for a frame, until it shows another file. */
export function usePdfFrame(pdf: Blob) {
    const [url, setUrl] = useState<string>()
    useLayoutEffect(() => {
        const next = URL.createObjectURL(pdf)
        setUrl(next)
        return () => URL.revokeObjectURL(next)
    }, [pdf])
    return { state: { url } }
}
