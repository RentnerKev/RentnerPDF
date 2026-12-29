import { createElement, Fragment, type ReactNode } from 'react'
import { usePdfDownloadLogic } from './Hooks/usePdfDownloadLogic.ts'
import type {
    PdfDownloadButtonProps,
    PdfDownloadProps,
} from './Types/pdf-download.types.ts'

/**
 * A button that renders a document in the browser and downloads the PDF.
 * Nothing renders before the click, so a page with the button loads neither
 * the WebAssembly engine nor the fonts until then. Other props go to the
 * `<button>`. For a PDF that a server renders, a link to its route is enough.
 *
 * ```tsx
 * <PdfDownload
 *     document={<Invoice invoice={invoice} />}
 *     fileName="invoice.pdf"
 *     fallback="Rendering …"
 *     error={(error) => <p role="alert">{String(error)}</p>}
 * >
 *     Download
 * </PdfDownload>
 * ```
 *
 * @experimental Exempt from SemVer in 1.x until promoted, like `usePdf`.
 */
export function PdfDownload(props: PdfDownloadProps): ReactNode {
    // A server calls no hooks, as in `PdfPreview`.
    return createElement(
        'window' in globalThis ? PdfDownloadControl : PdfDownloadButton,
        props,
    )
}

function PdfDownloadControl(props: PdfDownloadProps): ReactNode {
    const { state, handler } = usePdfDownloadLogic(props)
    const { download, isRendering } = state
    const { error } = props
    return createElement(
        Fragment,
        null,
        createElement(PdfDownloadButton, {
            ...props,
            isRendering,
            onClick: handler.handleClick,
        }),
        download.status === 'failed' &&
            (typeof error === 'function' ? error(download.error) : error),
    )
}

function PdfDownloadButton({
    document,
    fileName: _fileName,
    engine: _engine,
    fallback,
    error: _error,
    children,
    disabled,
    isRendering = false,
    ...button
}: PdfDownloadButtonProps): ReactNode {
    return createElement(
        'button',
        {
            ...button,
            type: 'button',
            disabled: disabled || document === null || document === undefined,
            // Not `disabled`, which would take the focus from the button.
            ...(isRendering && { 'aria-busy': true, 'aria-disabled': true }),
        },
        isRendering ? (fallback ?? children) : children,
    )
}
