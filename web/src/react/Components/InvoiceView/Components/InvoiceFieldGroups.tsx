/** @jsxImportSource react */
import type { ReactElement } from 'react'
import type {
    InvoiceFieldGroup,
    InvoiceValueProps,
} from '../Types/invoice-view.types.ts'
import { InvoiceFieldList } from './InvoiceFieldList.tsx'

/** Parties or payment means, each under a heading of its own. */
export function InvoiceFieldGroups({
    part,
    original,
    groups,
}: InvoiceValueProps & {
    readonly groups: readonly InvoiceFieldGroup[]
}): ReactElement {
    return (
        <>
            {groups.map((group, index) => (
                <div key={index}>
                    <h4 {...part('invoiceHeading')}>{group.title}</h4>
                    <InvoiceFieldList
                        part={part}
                        original={original}
                        fields={group.fields}
                    />
                </div>
            ))}
        </>
    )
}
