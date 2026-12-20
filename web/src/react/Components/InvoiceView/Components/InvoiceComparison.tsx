/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { useInvoiceComparisonLogic } from '../Hooks/useInvoiceComparisonLogic.ts'
import type {
    InvoiceComparisonProps,
    InvoiceComparisonStatus,
} from '../Types/invoice-comparison.ts'
import { InvoiceSection } from './InvoiceSection.tsx'
import { InvoiceValue } from './InvoiceValue.tsx'

const statusNames: Readonly<Record<InvoiceComparisonStatus, string>> = {
    match: 'Matches',
    different: 'Differs',
    missing: 'Not found',
    unclear: 'Not comparable',
}

/**
 * Where the text of the pages shows the values of the invoice data, with a
 * button for each page that has one.
 */
export const InvoiceComparison = memo(function InvoiceComparison({
    part,
    original,
    invoice,
    pages,
}: InvoiceComparisonProps): ReactElement {
    const { state, handler } = useInvoiceComparisonLogic(invoice, pages)
    const { comparison } = state
    return (
        <InvoiceSection
            part={part}
            title="Comparison with the pages"
            headingId={state.headingId}
        >
            <p {...part('invoiceNote')}>
                A heuristic look for these values in the text of the pages. It
                can miss a value or find it in the wrong place, and it does not
                replace a validation of the invoice.
            </p>
            <p role="status" {...part('invoiceComparisonSummary')}>
                {comparison.status === 'ready'
                    ? comparison.summary
                    : comparison.status === 'reading'
                      ? 'Reading the text of the pages…'
                      : 'Could not read the text of the pages.'}
            </p>
            {comparison.status === 'ready' && (
                <ul
                    {...part('invoiceComparison')}
                    aria-labelledby={state.headingId}
                >
                    {comparison.result.fields.map((field) => (
                        <li
                            key={field.key}
                            {...part('invoiceComparedField')}
                            data-status={field.status}
                        >
                            <span>{field.label}</span>
                            <span>
                                <InvoiceValue
                                    text={field.text}
                                    original={original}
                                />
                            </span>
                            <span {...part('invoiceComparisonStatus')}>
                                {statusNames[field.status]}
                            </span>
                            <span>
                                {field.detail}
                                {field.jumps.map((jump) => (
                                    <button
                                        key={jump.page}
                                        type="button"
                                        {...part('button', 'invoiceJumpButton')}
                                        aria-label={`${field.label} on page ${jump.page + 1}`}
                                        onClick={() => handler.handleJump(jump)}
                                    >
                                        Page {jump.page + 1}
                                    </button>
                                ))}
                            </span>
                        </li>
                    ))}
                </ul>
            )}
        </InvoiceSection>
    )
})
