/** @jsxImportSource react */
import type { ReactElement } from 'react'
import {
    PdfViewerContext,
    usePdfViewerAppearance,
} from './Hooks/usePdfViewerAppearance.ts'
import type { PdfViewerProviderProps } from './Types/viewer.types.ts'

/** Share appearance defaults across viewers without sharing document state. */
export function PdfViewerProvider(props: PdfViewerProviderProps): ReactElement {
    const value = usePdfViewerAppearance(props)
    return <PdfViewerContext value={value}>{props.children}</PdfViewerContext>
}
