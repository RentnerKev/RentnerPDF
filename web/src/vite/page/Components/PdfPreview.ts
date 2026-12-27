import {
    PdfPreview as Preview,
    type PdfLivePreviewProps,
    type PdfPreviewProps,
} from '@rentnerkev/pdf/react'
import { createElement, type ReactNode } from 'react'
import { useRefreshes } from '../Hooks/useRefreshes.ts'
import { refreshedUrl } from '../refreshed-url.ts'

/** `PdfPreview` on a page of `vite dev`. */
export function PdfPreview<Input>(
    props: PdfPreviewProps | PdfLivePreviewProps<Input>,
): ReactNode {
    const refreshes = useRefreshes()
    // `document` is a new prop after a change.
    if (!('render' in props)) return createElement(Preview, props)
    const { input, render } = props
    if (typeof render === 'string')
        return createElement(Preview<Input>, {
            ...props,
            render: refreshedUrl(render, refreshes),
        })
    // Another function alone does not render again.
    return createElement(Preview<{ input: Input; refreshes: number }>, {
        ...props,
        input: { input, refreshes },
        render: (shown, options) => render(shown.input, options),
    })
}
