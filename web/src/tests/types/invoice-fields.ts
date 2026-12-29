// `inputFields` lists exactly the fields of every object in the input of an
// invoice: `createInvoice()` would refuse a new one that is missing there.
import type { inputFields } from '../../invoice/fields.ts'
import type { InputKind } from '../../invoice/Types/fields.types.ts'
import type * as Input from '../../invoice/Types/invoice.types.ts'

type Names<Kind extends InputKind> = (typeof inputFields)[Kind][number]

interface InputTypes {
    invoice: Input.InvoiceInput
    party: Input.InvoicePartyInput
    address: Input.InvoiceAddress
    electronicAddress: Input.InvoiceElectronicAddress
    contact: Input.InvoiceContact
    tax: Input.InvoiceTaxInput
    line: Input.InvoiceLineInput
    allowance: Input.InvoiceAllowanceInput
    payment: Input.InvoicePaymentInput
}

/** The fields that only one of the two has. */
type Difference<Kind extends InputKind> =
    | Exclude<Names<Kind>, keyof InputTypes[Kind]>
    | Exclude<keyof InputTypes[Kind], Names<Kind>>

// An error here names the fields that are missing or too many.
export const complete: {
    [Kind in InputKind]: [Difference<Kind>] extends [never]
        ? true
        : Difference<Kind>
} = {
    invoice: true,
    party: true,
    address: true,
    electronicAddress: true,
    contact: true,
    tax: true,
    line: true,
    allowance: true,
    payment: true,
}
