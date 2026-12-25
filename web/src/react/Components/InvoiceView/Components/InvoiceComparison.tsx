/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { useInvoiceComparisonLogic } from '../Hooks/useInvoiceComparisonLogic.ts'
import type { InvoiceComparisonProps } from '../Types/invoice-comparison.types.ts'
import { InvoiceSection } from './InvoiceSection.tsx'
import { InvoiceValue } from './InvoiceValue.tsx'

/**
 * Where the text of the pages shows the values of the invoice data, with a
 * button for each page that has one.
 */
export const InvoiceComparison = memo(function InvoiceComparison(
    props: InvoiceComparisonProps,
): ReactElement {
    const { part, original } = props
    const { text } = part
    const { state, handler } = useInvoiceComparisonLogic(props)
    const { comparison } = state
    const statusNames = {
        match: text('statusMatch', 'Matches'),
        different: text('statusDifferent', 'Differs'),
        missing: text('statusMissing', 'Not found'),
        unclear: text('statusUnclear', 'Not comparable'),
    }
    return (
        <InvoiceSection
            part={part}
            title={text('comparison', 'Comparison with the pages')}
            headingId={state.headingId}
        >
            <p {...part('invoiceNote')}>
                {text(
                    'comparisonNote',
                    'A heuristic look for these values in the text of the pages. It can miss a value or find it in the wrong place, and it does not replace a validation of the invoice.',
                )}
            </p>
            <p role="status" {...part('invoiceComparisonSummary')}>
                {state.summary}
            </p>
            {comparison.status === 'ready' && (
                <ul
                    {...part('invoiceComparison')}
                    aria-labelledby={state.headingId}
                >
                    {comparison.result.fields.map((field) => {
                        const label = field.label(text)
                        return (
                            <li
                                key={field.key}
                                {...part('invoiceComparedField')}
                                data-status={field.status}
                            >
                                <span>{label}</span>
                                <span>
                                    <InvoiceValue
                                        text={field.text(text)}
                                        original={original}
                                    />
                                </span>
                                <span {...part('invoiceComparisonStatus')}>
                                    {statusNames[field.status]}
                                </span>
                                <span>
                                    {field.detail?.(text)}
                                    {field.jumps.map((jump) => {
                                        const page = jump.page + 1
                                        return (
                                            <button
                                                key={page}
                                                type="button"
                                                {...part(
                                                    'button',
                                                    'invoiceJumpButton',
                                                )}
                                                aria-label={text(
                                                    'valueOnPage',
                                                    `${label} on page ${page}`,
                                                    label,
                                                    page,
                                                )}
                                                onClick={() =>
                                                    handler.handleJump(jump)
                                                }
                                            >
                                                {text(
                                                    'page',
                                                    `Page ${page}`,
                                                    page,
                                                )}
                                            </button>
                                        )
                                    })}
                                </span>
                            </li>
                        )
                    })}
                </ul>
            )}
        </InvoiceSection>
    )
})
