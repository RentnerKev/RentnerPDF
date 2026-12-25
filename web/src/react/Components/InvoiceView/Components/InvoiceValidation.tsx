/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { validationNote } from '../../../../invoice/xml-invoice-report.ts'
import { useInvoiceValidationLogic } from '../Hooks/useInvoiceValidationLogic.ts'
import { validationCss } from '../invoice-validation-styles.ts'
import type { InvoiceValidationProps } from '../Types/invoice-validation.types.ts'
import { InvoiceFindingList } from './InvoiceFindingList.tsx'
import { InvoiceSection } from './InvoiceSection.tsx'

/**
 * The verdict of the validation of the XML with its findings, errors first.
 * The invoice view loads it on demand.
 */
export const InvoiceValidation = memo(function InvoiceValidation(
    props: InvoiceValidationProps,
): ReactElement {
    const { part, unstyled, nonce } = props
    const { text } = part
    const { state, handler } = useInvoiceValidationLogic(props)
    return (
        <InvoiceSection
            part={part}
            title={text('validation', 'Validation')}
            headingId={state.headingId}
        >
            {!unstyled && <style nonce={nonce}>{validationCss}</style>}
            <p {...part('invoiceNote')}>
                {text('validationNote', validationNote)}
            </p>
            <p
                role="status"
                {...part('invoiceValidationStatus')}
                data-verdict={state.verdict}
            >
                {state.summary}
            </p>
            {state.details.length > 0 && (
                <ul {...part('invoiceValidationDetails')}>
                    {state.details.map(({ label, value }) => (
                        <li key={label}>
                            {label}: {value}
                        </li>
                    ))}
                </ul>
            )}
            {state.canDownloadReport && (
                <div {...part('invoiceValidationActions')}>
                    <button
                        type="button"
                        {...part('button', 'downloadInvoiceReportButton')}
                        onClick={handler.handleDownloadReport}
                    >
                        {text('downloadInvoiceReportButton', 'Download report')}
                    </button>
                </div>
            )}
            {state.unchecked.length > 0 && (
                <>
                    <h4 {...part('invoiceHeading')}>
                        {text('notChecked', 'Not checked')}
                    </h4>
                    <ul {...part('invoiceUnchecked')}>
                        {state.unchecked.map(({ message, isEnglish }) => (
                            <li
                                key={message}
                                lang={isEnglish ? part.english : undefined}
                            >
                                {message}
                            </li>
                        ))}
                    </ul>
                </>
            )}
            {state.isTruncated && (
                <p {...part('invoiceNote')}>
                    {text(
                        'findingsTruncated',
                        'The validation found more than the 1,000 findings listed here.',
                    )}
                </p>
            )}
            {state.groups.map((group) => (
                <InvoiceFindingList
                    key={group.severity}
                    part={part}
                    group={group}
                    onShowSection={handler.handleShowSection}
                />
            ))}
        </InvoiceSection>
    )
})
