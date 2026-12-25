// Fields of the invoice view. One without values is left out.
import type {
    InvoiceField,
    InvoiceFieldGroup,
    InvoiceText,
} from './Types/invoice-view.types.ts'

/** A field with the values that exist, or undefined without any. */
export function field(
    label: string,
    ...values: readonly (InvoiceText | undefined)[]
): InvoiceField | undefined {
    const present = values.filter((value) => value !== undefined)
    return present.length === 0 ? undefined : { label, values: present }
}

export function fields(
    list: readonly (InvoiceField | undefined)[],
): readonly InvoiceField[] {
    return list.filter((entry) => entry !== undefined)
}

export function group(
    title: string,
    list: readonly (InvoiceField | undefined)[],
): InvoiceFieldGroup | undefined {
    const present = fields(list)
    return present.length === 0 ? undefined : { title, fields: present }
}
