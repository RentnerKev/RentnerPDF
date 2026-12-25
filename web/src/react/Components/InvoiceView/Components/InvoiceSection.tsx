/** @jsxImportSource react */
import type { ReactElement, ReactNode } from 'react'
import type { ViewerPart } from '../../PdfViewer/viewer-styles.ts'

/**
 * A section of the invoice under a heading that also names its table. A
 * finding of the validation moves the focus to the heading.
 */
export function InvoiceSection({
    part,
    title,
    headingId,
    children,
}: {
    readonly part: ViewerPart
    readonly title: string
    readonly headingId: string
    readonly children: ReactNode
}): ReactElement {
    return (
        <section {...part('invoiceSection')}>
            <h3 id={headingId} tabIndex={-1} {...part('invoiceHeading')}>
                {title}
            </h3>
            {children}
        </section>
    )
}
