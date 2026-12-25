/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type { InvoiceText } from '../Types/invoice-view.types.ts'

/**
 * A value formatted, with the text of the XML as its tooltip, or as the XML
 * has it in the view of the original values.
 */
export function InvoiceValue({
    text,
    original,
}: {
    readonly text: InvoiceText | undefined
    readonly original: boolean
}): ReactElement | null {
    if (text === undefined) return null
    if (original || text.shown === text.original) return <>{text.original}</>
    return <span title={`XML: ${text.original}`}>{text.shown}</span>
}
