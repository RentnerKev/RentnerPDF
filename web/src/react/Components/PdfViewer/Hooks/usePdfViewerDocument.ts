import { useState } from 'react'
import { sameDocument } from '../../../same-document.ts'
import type {
    PdfViewerProps,
    ViewerDocumentState,
} from '../Types/viewer.types.ts'
import { useViewerFile } from './useViewerFile.ts'
import { useViewerLayout } from './useViewerLayout.ts'

/** Opens the viewer's source: a PDF file or a RentnerPDF document. */
export function usePdfViewerDocument(
    {
        source,
        assetBaseUrl,
        password,
        onProgress,
        rangeRequests,
    }: Pick<
        PdfViewerProps,
        'source' | 'assetBaseUrl' | 'password' | 'onProgress' | 'rangeRequests'
    >,
    onError: (error: unknown) => void,
): ViewerDocumentState {
    const next =
        typeof source !== 'string' && 'document' in source ? source : undefined
    const [layout, setLayout] = useState(next)
    // An element created again with the same props is the same document.
    if (next !== layout && !sameDocument(next, layout)) setLayout(next)
    const base = assetBaseUrl?.toString()
    const file = useViewerFile(
        typeof source !== 'string' && 'document' in source ? undefined : source,
        base,
        onError,
        password,
        onProgress,
        rangeRequests,
    )
    const document = useViewerLayout(
        next === undefined ? undefined : layout,
        base,
        onError,
    )
    return next === undefined ? file : document
}
