// Finds fields that `createInvoice()` does not know, such as `discount` on a
// line. The type checker misses them in JavaScript, in data of a database and
// in spread objects, and nobody would notice that the invoice lacks their values.
import { closestName } from '../engine/closest-name.ts'
import type { InputKind } from './Types/fields.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'

/**
 * The fields of every object in the input.
 * `tests/types/invoice-fields.ts` compares them with the types.
 */
export const inputFields = {
    invoice: [
        'number',
        'issueDate',
        'dueDate',
        'deliveryDate',
        'delivery',
        'invoicingPeriod',
        'currency',
        'type',
        'precedingInvoices',
        'seller',
        'buyer',
        'buyerReference',
        'purchaseOrderReference',
        'salesOrderReference',
        'contractReference',
        'projectReference',
        'despatchAdviceReference',
        'tax',
        'lines',
        'charges',
        'allowances',
        'prepaidAmount',
        'payment',
        'paymentTerms',
        'notes',
    ],
    party: [
        'id',
        'name',
        'address',
        'vatId',
        'taxRegistrationId',
        'legalRegistrationId',
        'electronicAddress',
        'contact',
    ],
    address: ['line1', 'line2', 'city', 'postalCode', 'countryCode'],
    electronicAddress: ['id', 'scheme'],
    contact: ['name', 'telephone', 'email'],
    period: ['start', 'end'],
    delivery: ['partyName', 'address'],
    precedingInvoice: ['number', 'issueDate'],
    tax: ['category', 'rate', 'exemptionReason', 'exemptionReasonCode'],
    line: [
        'id',
        'name',
        'description',
        'sellerItemId',
        'buyerItemId',
        'standardId',
        'period',
        'quantity',
        'unit',
        'unitCode',
        'unitPrice',
        'charges',
        'allowances',
        'tax',
    ],
    standardId: ['id', 'scheme'],
    /** Also a charge, which has the same fields. */
    allowance: ['amount', 'tax', 'reason', 'reasonCode'],
    lineAllowance: ['amount', 'percentage', 'reason', 'reasonCode'],
    creditTransfer: ['meansCode', 'iban', 'accountName', 'bic', 'reference'],
    directDebit: [
        'meansCode',
        'mandateReference',
        'creditorId',
        'debitedIban',
        'reference',
    ],
} as const

/**
 * What `createInvoice()` adds to its input. A finished invoice can be the
 * input of another one, such as its credit note, and these amounts are then
 * calculated again.
 */
const calculatedFields: Readonly<Partial<Record<InputKind, string[]>>> = {
    invoice: ['taxBreakdown', 'totals'],
    line: ['netAmount'],
    lineAllowance: ['baseAmount'],
}

/** The path of a field, for example `lines[0].discount`. */
function fieldPath(kind: InputKind, path: string, name: string): string {
    // Data of an application can have any names, also long ones.
    const isPlain = /^[\p{L}_$][\p{L}\p{N}_$]{0,63}$/u.test(name)
    const field = isPlain ? name : `[${JSON.stringify(name.slice(0, 64))}]`
    if (kind === 'invoice') return field
    return isPlain ? `${path}.${field}` : path + field
}

/** Whether a field has a value. A getter that throws is no reason to stop. */
function hasValue(value: object, name: string): boolean {
    try {
        return Reflect.get(value, name) !== undefined
    } catch {
        return true
    }
}

/** Reports the fields of the object at `path` that its kind does not have. */
export function reportUnknownFields(
    value: object,
    kind: InputKind,
    path: string,
    report: ReportMistake,
): void {
    const known: readonly string[] = inputFields[kind]
    for (const name in value) {
        if (known.includes(name) || calculatedFields[kind]?.includes(name))
            continue
        if (!hasValue(value, name)) continue
        // The longest first: `unitprice` is closer to `unitPrice` than to `unit`.
        const meant = closestName(
            name,
            known.toSorted((a, b) => b.length - a.length),
        )
        // A field that is there as well was not meant.
        const isThere = meant !== undefined && hasValue(value, meant)
        report(
            fieldPath(kind, path, name),
            meant === undefined || isThere
                ? 'Unknown field, which createInvoice() would leave out'
                : `Unknown field. Did you mean "${meant}"?`,
        )
    }
}
