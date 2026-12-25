/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type { ViewerPart } from '../../PdfViewer/viewer-styles.ts'
import type {
    InvoiceFindingGroup,
    InvoiceValidationLogicResult,
} from '../Types/invoice-validation.types.ts'

/**
 * The findings of one severity under a summary that opens and closes them.
 * Each names its rule, business terms, message and place in the XML, with a
 * button for each section of the view that shows its terms.
 */
export function InvoiceFindingList({
    part,
    group,
    onShowSection,
}: {
    readonly part: ViewerPart
    readonly group: InvoiceFindingGroup
    readonly onShowSection: InvoiceValidationLogicResult['handler']['handleShowSection']
}): ReactElement {
    const { text } = part
    return (
        <details {...part('invoiceFindingGroup')} open={group.isOpen}>
            <summary>{group.title}</summary>
            <ul {...part('invoiceFindings')} aria-label={group.title}>
                {group.findings.map(({ key, finding, position, targets }) => (
                    <li
                        key={key}
                        {...part('invoiceFinding')}
                        data-severity={finding.severity}
                    >
                        <p>
                            <span {...part('invoiceFindingRule')}>
                                {finding.rule}
                            </span>
                            {finding.fields.length > 0 &&
                                ` · ${finding.fields.join(', ')}`}
                        </p>
                        <p lang={part.english}>{finding.message}</p>
                        <p {...part('invoiceFindingPosition')}>
                            {position} <code>{finding.path}</code>
                        </p>
                        {targets.length > 0 && (
                            <div>
                                {targets.map((target) => (
                                    <button
                                        key={target.headingId}
                                        type="button"
                                        {...part('button', 'invoiceJumpButton')}
                                        aria-label={text(
                                            'findingInSection',
                                            `${finding.rule} in ${target.title}`,
                                            finding.rule,
                                            target.title,
                                        )}
                                        onClick={(event) =>
                                            onShowSection(
                                                event,
                                                target.headingId,
                                            )
                                        }
                                    >
                                        {target.title}
                                    </button>
                                ))}
                            </div>
                        )}
                    </li>
                ))}
            </ul>
        </details>
    )
}
