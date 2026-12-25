/** @jsxImportSource react */
import type { ReactElement } from 'react'
import { useInvoiceTableLogic } from '../Hooks/useInvoiceTableLogic.ts'
import type { InvoiceTableProps } from '../Types/invoice-view.types.ts'

const frame = { overflowX: 'auto' } as const

/**
 * A table named by the heading of its section. One that does not fit scrolls
 * sideways in its frame, also with the keyboard, and the text around it stays.
 */
export function InvoiceTable({
    part,
    headingId,
    isTotals = false,
    children,
}: InvoiceTableProps): ReactElement {
    const { state, refs } = useInvoiceTableLogic()
    return (
        <div
            ref={refs.frame}
            style={frame}
            {...(state.isScrollable && {
                role: 'region',
                'aria-labelledby': headingId,
                tabIndex: 0,
            })}
        >
            <table
                {...(isTotals
                    ? part('invoiceTable', 'invoiceTotals')
                    : part('invoiceTable'))}
                aria-labelledby={headingId}
            >
                {children}
            </table>
        </div>
    )
}
