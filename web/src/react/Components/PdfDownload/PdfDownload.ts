import { createElement, Fragment, type ReactNode } from 'react'
import { usePdfDownloadLogic } from './Hooks/usePdfDownloadLogic.ts'
import type {
    PdfDownloadProps,
    PdfDownloadViewProps,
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
 * @experimental Stable from v1.6.0 on, unless an incompatible change follows
 * after v1.5.0.
 */
export function PdfDownload(props: PdfDownloadProps): ReactNode {
    // A server calls no hooks, as in `PdfPreview`.
    return createElement(
        'window' in globalThis ? PdfDownloadControl : PdfDownloadView,
        props,
    )
}

function PdfDownloadControl(props: PdfDownloadProps): ReactNode {
    const { state, handler } = usePdfDownloadLogic(props)
    return createElement(PdfDownloadView, {
        ...props,
        state: state.download,
        onClick: handler.handleClick,
    })
}

/**
 * The button and its error. A server renders the same positions as the
 * browser, so `useId()` in the content of the button gives the same ID.
 */
function PdfDownloadView({
    document,
    fileName: _fileName,
    engine: _engine,
    fallback,
    error,
    children,
    disabled,
    state,
    ...button
}: PdfDownloadViewProps): ReactNode {
    const isRendering = state?.status === 'rendering'
    return createElement(
        Fragment,
        null,
        createElement(
            'button',
            {
                ...button,
                type: 'button',
                disabled:
                    disabled || document === null || document === undefined,
                // Not `disabled`, which would take the focus from the button.
                ...(isRendering && {
                    'aria-busy': true,
                    'aria-disabled': true,
                }),
            },
            isRendering ? (fallback ?? children) : children,
        ),
        state?.status === 'failed' &&
            (typeof error === 'function' ? error(state.error) : error),
    )
}
