// The lines and allowances of an invoice, with their exact amounts.
import { inputUnitCode } from './codes.ts'
import { decimalAmount, readDecimal, roundDecimal } from './decimal.ts'
import { inputArray, inputObject, inputText, optionalText } from './input.ts'
import { addToGroup, itemTax, netCentsOf } from './tax.ts'
import type {
    InvoiceAllowance,
    InvoiceAllowanceInput,
    InvoiceInput,
    InvoiceLine,
    InvoiceLineInput,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { DefaultTax, TaxGroups } from './Types/tax.types.ts'
import { taxPath } from './validation.ts'

/** What the lines and the allowances of an invoice share. */
interface ItemContext {
    readonly invoiceTax: DefaultTax
    /** The amounts by VAT, to which each line and allowance adds its own. */
    readonly groups: TaxGroups
    readonly report: ReportMistake
}

/** The items without wrong ones, and the sum of their net amounts. */
interface ReadItems<T> {
    readonly items: readonly T[]
    readonly cents: bigint
}

function readLine(
    value: InvoiceLineInput,
    index: number,
    ids: Set<string>,
    { invoiceTax, groups, report }: ItemContext,
): { line: InvoiceLine; cents: bigint } | undefined {
    const path = `lines[${index}]`
    const input = inputObject(value, 'line', path, report)
    if (input === undefined) return undefined
    const quantity = readDecimal(input.quantity, `${path}.quantity`, report)
    if (quantity?.units === 0n)
        report(`${path}.quantity`, 'Expected a positive quantity')
    const price = readDecimal(input.unitPrice, `${path}.unitPrice`, report)
    const id = optionalText(input.id, `${path}.id`, report) ?? String(index + 1)
    const name = inputText(input.name, `${path}.name`, report)
    const unitCode = inputUnitCode(input.unitCode, `${path}.unitCode`, report)
    const tax = itemTax(input.tax, path, invoiceTax, report)
    if (id !== '' && ids.has(id))
        report(`${path}.id`, 'Invoice line identifiers must be unique')
    ids.add(id)
    if (!tax) return undefined
    const cents =
        quantity && price
            ? roundDecimal(
                  quantity.units * price.units * 100n,
                  quantity.divisor * price.divisor,
              )
            : 0n
    // Also without an amount: its reasons may contradict those of others.
    const reasonPath = taxPath(tax.tax, invoiceTax.read?.tax, path)
    addToGroup(groups, tax, cents, reasonPath, report)
    if (!quantity || !price) return undefined
    const line = Object.freeze({
        id,
        name,
        quantity: quantity.text,
        unitCode,
        unitPrice: price.text,
        netAmount: decimalAmount(cents),
        tax: tax.tax,
    })
    return { line, cents }
}

export function readLines(
    value: InvoiceInput['lines'],
    context: ItemContext,
): ReadItems<InvoiceLine> {
    const { report } = context
    const values = inputArray(value, 'lines', report)
    if (values?.length === 0)
        report('lines', 'An invoice must have at least one line', 'BR-16')
    const ids = new Set<string>()
    const items: InvoiceLine[] = []
    let cents = 0n
    for (const [index, line] of values?.entries() ?? []) {
        const read = readLine(line, index, ids, context)
        if (read === undefined) continue
        items.push(read.line)
        cents += read.cents
    }
    return { items: Object.freeze(items), cents }
}

function readAllowance(
    value: InvoiceAllowanceInput,
    index: number,
    linesComplete: boolean,
    { invoiceTax, groups, report }: ItemContext,
): { allowance: InvoiceAllowance; cents: bigint } | undefined {
    const path = `allowances[${index}]`
    const input = inputObject(value, 'allowance', path, report)
    if (input === undefined) return undefined
    const amount = readDecimal(input.amount, `${path}.amount`, report, 2)
    const tax = itemTax(input.tax, path, invoiceTax, report)
    const reason = optionalText(input.reason, `${path}.reason`, report)
    const reasonCode = optionalText(
        input.reasonCode,
        `${path}.reasonCode`,
        report,
    )
    if (!tax) return undefined
    const cents = amount ? (amount.units * 100n) / amount.divisor : 0n
    // The amount of a wrong line is unknown, so the sum says nothing then.
    const tooHigh = linesComplete && netCentsOf(groups, tax.tax) < cents
    if (tooHigh) {
        report(
            `${path}.amount`,
            'Allowance exceeds the net amount in its VAT breakdown',
        )
    }
    // The next allowance is not to blame for one that is too high.
    const reasonPath = taxPath(tax.tax, invoiceTax.read?.tax, path)
    addToGroup(groups, tax, tooHigh ? 0n : -cents, reasonPath, report)
    if (!amount || tooHigh) return undefined
    const allowance = Object.freeze({
        amount: decimalAmount(cents),
        tax: tax.tax,
        reason,
        reasonCode,
    })
    return { allowance, cents }
}

export function readAllowances(
    value: InvoiceInput['allowances'],
    linesComplete: boolean,
    context: ItemContext,
): ReadItems<InvoiceAllowance> {
    const values =
        value === undefined
            ? undefined
            : inputArray(value, 'allowances', context.report)
    const items: InvoiceAllowance[] = []
    let cents = 0n
    for (const [index, allowance] of values?.entries() ?? []) {
        const read = readAllowance(allowance, index, linesComplete, context)
        if (read === undefined) continue
        items.push(read.allowance)
        cents += read.cents
    }
    return { items: Object.freeze(items), cents }
}
