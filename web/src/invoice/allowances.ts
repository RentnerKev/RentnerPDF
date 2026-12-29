// The allowances and charges of an invoice and of its lines, with their exact
// amounts.
import {
    decimalAmount,
    readCents,
    readDecimal,
    roundDecimal,
} from './decimal.ts'
import { inputObject, optionalText } from './input.ts'
import { optionalItems } from './items.ts'
import { addToGroup, itemTax, netCentsOf } from './tax.ts'
import type {
    InvoiceAllowance,
    InvoiceAllowanceInput,
    InvoiceInput,
    InvoiceLineAllowance,
    InvoiceLineAllowanceInput,
    InvoiceLineInput,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { ItemContext, ReadItem, ReadItems } from './Types/items.types.ts'
import { taxPath } from './validation.ts'

type Kind = 'allowances' | 'charges'

/**
 * "Discount" in the code list UNTDID 5189. EN 16931 wants a reason for every
 * allowance; the reasons for charges have no such general code.
 */
const discountCode = '95'

function readReason(
    input: InvoiceLineAllowanceInput,
    kind: Kind,
    path: string,
    report: ReportMistake,
) {
    const reason = optionalText(input.reason, `${path}.reason`, report)
    const code = optionalText(input.reasonCode, `${path}.reasonCode`, report)
    const isPlainDiscount = kind === 'allowances' && reason === undefined
    return {
        reason,
        reasonCode: code ?? (isPlainDiscount ? discountCode : undefined),
    }
}

function readAllowance(
    value: InvoiceAllowanceInput,
    kind: Kind,
    path: string,
    netComplete: boolean,
    { invoiceTax, groups, report }: ItemContext,
): ReadItem<InvoiceAllowance> | undefined {
    const input = inputObject(value, 'allowance', path, report)
    if (input === undefined) return undefined
    const cents = readCents(input.amount, `${path}.amount`, report)
    const tax = itemTax(input.tax, path, invoiceTax, report)
    const reason = readReason(input, kind, path, report)
    if (!tax) return undefined
    // The amount of a wrong line is unknown, so the sum says nothing then.
    const tooHigh =
        kind === 'allowances' &&
        netComplete &&
        netCentsOf(groups, tax.tax) < (cents ?? 0n)
    if (tooHigh) {
        report(
            `${path}.amount`,
            'Allowance exceeds the net amount in its VAT breakdown',
        )
    }
    // The next allowance is not to blame for one that is too high.
    const counted = tooHigh ? 0n : (cents ?? 0n)
    const reasonPath = taxPath(tax.tax, invoiceTax.read?.tax, path)
    addToGroup(
        groups,
        tax,
        kind === 'charges' ? counted : -counted,
        reasonPath,
        report,
    )
    if (cents === undefined || tooHigh) return undefined
    const item = Object.freeze({
        amount: decimalAmount(cents),
        tax: tax.tax,
        ...reason,
    })
    return { item, cents }
}

/** The allowances or charges of the whole invoice. */
export function readAllowances(
    value: InvoiceInput[Kind],
    kind: Kind,
    netComplete: boolean,
    context: ItemContext,
): ReadItems<InvoiceAllowance> {
    return optionalItems(value, kind, context.report, (entry, path) =>
        readAllowance(entry, kind, path, netComplete, context),
    )
}

/**
 * The amount of a line's allowance or charge. The input has either an amount
 * or a percentage. A finished one, as in the lines of another invoice, has
 * both and the base, and is calculated again.
 */
function readLineAmount(
    input: InvoiceLineAllowanceInput,
    baseCents: bigint | undefined,
    path: string,
    report: ReportMistake,
) {
    const { amount, percentage } = input
    const hasBase = Reflect.get(input, 'baseAmount') !== undefined
    if (hasBase && (amount === undefined || percentage === undefined)) {
        report(
            `${path}.baseAmount`,
            'Unknown field: a percentage is always one of the quantity times the unit price of the line',
        )
    }
    if (percentage === undefined) {
        if (amount === undefined) {
            report(
                path,
                'Expected an amount or a percentage, such as { amount: 5 } or { percentage: 10 }',
            )
            return undefined
        }
        const cents = readCents(amount, `${path}.amount`, report)
        return cents === undefined ? undefined : { cents }
    }
    if (amount !== undefined && !hasBase) {
        report(
            `${path}.amount`,
            'Expected an amount or a percentage, not both: createInvoice() calculates the amount of a percentage',
        )
    }
    const percent = readDecimal(percentage, `${path}.percentage`, report)
    if (percent === undefined || baseCents === undefined) return undefined
    return {
        cents: roundDecimal(baseCents * percent.units, 100n * percent.divisor),
        percentage: percent.text,
        baseAmount: decimalAmount(baseCents),
    }
}

function readLineAllowance(
    value: InvoiceLineAllowanceInput,
    kind: Kind,
    path: string,
    baseCents: bigint | undefined,
    report: ReportMistake,
): ReadItem<InvoiceLineAllowance> | undefined {
    const input = inputObject(value, 'lineAllowance', path, report)
    if (input === undefined) return undefined
    const read = readLineAmount(input, baseCents, path, report)
    const reason = readReason(input, kind, path, report)
    if (read === undefined) return undefined
    const { cents, percentage, baseAmount } = read
    const item = Object.freeze({
        amount: decimalAmount(cents),
        percentage,
        baseAmount,
        ...reason,
    })
    return { item, cents }
}

/**
 * The allowances and charges of the line at `path` and its net amount, which
 * is undefined after a mistake. Each percentage is one of `baseCents`, the
 * quantity times the price.
 */
export function readLineAllowances(
    input: InvoiceLineInput,
    path: string,
    baseCents: bigint | undefined,
    report: ReportMistake,
) {
    function read(kind: Kind, available: bigint | undefined) {
        let left = available
        return optionalItems(
            input[kind],
            `${path}.${kind}`,
            report,
            (value, itemPath) => {
                const entry = readLineAllowance(
                    value,
                    kind,
                    itemPath,
                    baseCents,
                    report,
                )
                if (entry === undefined || left === undefined) return entry
                if (entry.cents > left) {
                    const field =
                        entry.item.percentage === undefined
                            ? 'amount'
                            : 'percentage'
                    report(
                        `${itemPath}.${field}`,
                        'Allowance exceeds the amount of its line',
                    )
                    return undefined
                }
                left -= entry.cents
                return entry
            },
        )
    }
    const charges = read('charges', undefined)
    // Without the amount of a wrong charge, no allowance is known to exceed it.
    const total =
        baseCents === undefined || !charges.complete
            ? undefined
            : baseCents + charges.cents
    const allowances = read('allowances', total)
    return {
        allowances: allowances.items,
        charges: charges.items,
        netCents:
            total === undefined || !allowances.complete
                ? undefined
                : total - allowances.cents,
    }
}
