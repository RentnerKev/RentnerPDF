import {
    PdfViewer as Viewer,
    type PdfViewerProps,
} from '@rentnerkev/pdf/viewer'
import { createElement, type ReactElement } from 'react'
import { useRefreshedViewer } from '../Hooks/useRefreshedViewer.ts'

/** `PdfViewer` on a page of `vite dev`. */
export function PdfViewer(props: PdfViewerProps): ReactElement {
    return createElement(Viewer, useRefreshedViewer(props))
}
