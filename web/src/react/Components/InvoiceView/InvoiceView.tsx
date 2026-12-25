/** @jsxImportSource react */
import { memo, type ReactElement } from 'react'
import { onDemand } from '../../on-demand.ts'
import { InvoiceAllowanceCharges } from './Components/InvoiceAllowanceCharges.tsx'
import { InvoiceComparison } from './Components/InvoiceComparison.tsx'
import { InvoiceFieldGroups } from './Components/InvoiceFieldGroups.tsx'
import { InvoiceFieldList } from './Components/InvoiceFieldList.tsx'
import { InvoiceLines } from './Components/InvoiceLines.tsx'
import { InvoiceSection } from './Components/InvoiceSection.tsx'
import { InvoiceTaxBreakdown } from './Components/InvoiceTaxBreakdown.tsx'
import { InvoiceTotals } from './Components/InvoiceTotals.tsx'
import { useInvoiceViewLogic } from './Hooks/useInvoiceViewLogic.ts'
import { sectionTitle } from './invoice-view-model.ts'
import type { InvoiceViewProps } from './Types/invoice-view.types.ts'

// Its findings and their styles come with the first result.
const InvoiceValidation = onDemand(
    async () =>
        (await import('./Components/InvoiceValidation.tsx')).InvoiceValidation,
)

/**
 * The whole invoice in sections, each left out without data. The findings
 * of the validation come before the sections, above the data they point
 * to. With pages, the comparison with them comes first.
 */
export const InvoiceView = memo(function InvoiceView({
    part,
    invoice,
    pages,
    validation,
    unstyled = false,
    nonce,
    onError,
}: InvoiceViewProps): ReactElement {
    const { text } = part
    const { state, handler } = useInvoiceViewLogic(invoice, text)
    const { view, original, headingIds } = state
    const values = { part, original }
    return (
        <div {...part('invoiceData')}>
            <button
                type="button"
                {...part('button', 'originalValuesButton')}
                aria-pressed={original}
                onClick={handler.handleOriginalToggle}
            >
                {text('originalValuesButton', 'Show original values')}
            </button>
            {pages && (
                <InvoiceComparison
                    {...values}
                    invoice={invoice}
                    pages={pages}
                />
            )}
            {validation && (
                <InvoiceValidation
                    part={part}
                    validation={validation}
                    view={view}
                    headingIds={headingIds}
                    unstyled={unstyled}
                    nonce={nonce}
                    onError={onError}
                />
            )}
            {view.document.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'document')}
                    headingId={headingIds.document}
                >
                    <InvoiceFieldList {...values} fields={view.document} />
                </InvoiceSection>
            )}
            {view.parties.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'parties')}
                    headingId={headingIds.parties}
                >
                    <InvoiceFieldGroups {...values} groups={view.parties} />
                </InvoiceSection>
            )}
            {view.delivery.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'delivery')}
                    headingId={headingIds.delivery}
                >
                    <InvoiceFieldList {...values} fields={view.delivery} />
                </InvoiceSection>
            )}
            {view.references.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'references')}
                    headingId={headingIds.references}
                >
                    <InvoiceFieldList
                        {...values}
                        fields={view.references}
                        onError={onError}
                    />
                </InvoiceSection>
            )}
            {view.lines.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={`${sectionTitle(text, 'lines')} (${view.lines.length})`}
                    headingId={headingIds.lines}
                >
                    <InvoiceLines
                        {...values}
                        lines={view.lines}
                        headingId={headingIds.lines}
                        expandedLines={state.expandedLines}
                        onToggle={handler.handleLineToggle}
                    />
                </InvoiceSection>
            )}
            {view.allowanceCharges.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'allowanceCharges')}
                    headingId={headingIds.allowanceCharges}
                >
                    <InvoiceAllowanceCharges
                        {...values}
                        rows={view.allowanceCharges}
                        headingId={headingIds.allowanceCharges}
                    />
                </InvoiceSection>
            )}
            {view.taxBreakdown.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'taxBreakdown')}
                    headingId={headingIds.taxBreakdown}
                >
                    <InvoiceTaxBreakdown
                        {...values}
                        rows={view.taxBreakdown}
                        headingId={headingIds.taxBreakdown}
                    />
                </InvoiceSection>
            )}
            {view.totals.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'totals')}
                    headingId={headingIds.totals}
                >
                    <InvoiceTotals
                        {...values}
                        totals={view.totals}
                        headingId={headingIds.totals}
                    />
                </InvoiceSection>
            )}
            {(view.payment.length > 0 || view.paymentMeans.length > 0) && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'payment')}
                    headingId={headingIds.payment}
                >
                    {view.payment.length > 0 && (
                        <InvoiceFieldList {...values} fields={view.payment} />
                    )}
                    <InvoiceFieldGroups
                        {...values}
                        groups={view.paymentMeans}
                    />
                </InvoiceSection>
            )}
            {view.notes.length > 0 && (
                <InvoiceSection
                    part={part}
                    title={sectionTitle(text, 'notes')}
                    headingId={headingIds.notes}
                >
                    <InvoiceFieldList {...values} fields={view.notes} />
                </InvoiceSection>
            )}
        </div>
    )
})
