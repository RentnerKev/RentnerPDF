// The lines of an invoice, with their exact amounts.
import { readLineAllowances } from './allowances.ts'
import { inputUnitCode } from './codes.ts'
import { decimalAmount, readDecimal, roundDecimal } from './decimal.ts'
import { inputObject, inputText, optionalText } from './input.ts'
import { readItems } from './items.ts'
import { readItemDetails } from './order-input.ts'
import { addToGroup, itemTax } from './tax.ts'
import type {
    InvoiceInput,
    InvoiceLine,
    InvoiceLineInput,
} from './Types/invoice.types.ts'
import type { ItemContext, ReadItem, ReadItems } from './Types/items.types.ts'
import { taxPath } from './validation.ts'

function readLine(
    value: InvoiceLineInput,
    path: string,
    index: number,
    ids: Set<string>,
    { invoiceTax, groups, report }: ItemContext,
): ReadItem<InvoiceLine> | undefined {
    const input = inputObject(value, 'line', path, report)
    if (input === undefined) return undefined
    const quantity = readDecimal(input.quantity, `${path}.quantity`, report)
    if (quantity?.units === 0n)
        report(`${path}.quantity`, 'Expected a positive quantity')
    const price = readDecimal(input.unitPrice, `${path}.unitPrice`, report)
    const id = optionalText(input.id, `${path}.id`, report) ?? String(index + 1)
    const name = inputText(input.name, `${path}.name`, report)
    const details = readItemDetails(input, path, report)
    const unitCode = inputUnitCode(input.unitCode, `${path}.unitCode`, report)
    const tax = itemTax(input.tax, path, invoiceTax, report)
    if (id !== '' && ids.has(id))
        report(`${path}.id`, 'Invoice line identifiers must be unique')
    ids.add(id)
    const { allowances, charges, netCents } = readLineAllowances(
        input,
        path,
        quantity &&
            price &&
            roundDecimal(
                quantity.units * price.units * 100n,
                quantity.divisor * price.divisor,
            ),
        report,
    )
    if (!tax) return undefined
    // Also without an amount: its reasons may contradict those of others.
    const reasonPath = taxPath(tax.tax, invoiceTax.read?.tax, path)
    addToGroup(groups, tax, netCents ?? 0n, reasonPath, report)
    if (!quantity || !price || netCents === undefined) return undefined
    const item = Object.freeze({
        id,
        name,
        ...details,
        quantity: quantity.text,
        unitCode,
        unitPrice: price.text,
        allowances,
        charges,
        netAmount: decimalAmount(netCents),
        tax: tax.tax,
    })
    return { item, cents: netCents }
}

export function readLines(
    value: InvoiceInput['lines'],
    context: ItemContext,
): ReadItems<InvoiceLine> {
    const { report } = context
    const ids = new Set<string>()
    const lines = readItems(value, 'lines', report, (line, path, index) =>
        readLine(line, path, index, ids, context),
    )
    if (lines.complete && lines.items.length === 0)
        report('lines', 'An invoice must have at least one line', 'BR-16')
    return lines
}
