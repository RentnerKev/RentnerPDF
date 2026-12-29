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
    period: Input.InvoicePeriod
    delivery: Input.InvoiceDelivery
    precedingInvoice: Input.InvoicePrecedingInvoice
    standardId: Input.InvoiceStandardId
    tax: Input.InvoiceTaxInput
    line: Input.InvoiceLineInput
    allowance: Input.InvoiceAllowanceInput
    lineAllowance: Input.InvoiceLineAllowanceInput
    creditTransfer: Input.InvoiceCreditTransferInput
    directDebit: Input.InvoiceDirectDebitInput
}

/** The fields of a type that can have a value: not those of type `never`. */
type FieldsOf<Type> = {
    [Name in keyof Type]-?: [Type[Name]] extends [undefined] ? never : Name
}[keyof Type]

/** The fields that only one of the two has. */
type Difference<Kind extends InputKind> =
    | Exclude<Names<Kind>, FieldsOf<InputTypes[Kind]>>
    | Exclude<FieldsOf<InputTypes[Kind]>, Names<Kind>>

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
    period: true,
    delivery: true,
    precedingInvoice: true,
    standardId: true,
    tax: true,
    line: true,
    allowance: true,
    lineAllowance: true,
    creditTransfer: true,
    directDebit: true,
}

/** Charges are read as allowances, so they must have the same fields. */
export const charges: [
    Exclude<keyof Input.InvoiceChargeInput, Names<'allowance'>>,
    Exclude<keyof Input.InvoiceLineChargeInput, Names<'lineAllowance'>>,
] extends [never, never]
    ? true
    : never = true
