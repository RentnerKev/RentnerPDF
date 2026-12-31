// The VAT of an invoice: what its input says, and the breakdown by category
// and rate.
import { closestName } from '../engine/closest-name.ts'
import { decimalAmount, readDecimal, roundDecimal } from './decimal.ts'
import { inputObject, optionalText } from './input.ts'
import { expected } from './issues.ts'
import type {
    InvoiceTax,
    InvoiceTaxCategory,
    InvoiceTaxSubtotal,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type {
    Decimal,
    DefaultTax,
    ReadTax,
    TaxGroups,
    TaxValue,
} from './Types/tax.types.ts'
import {
    exemptionCodes,
    knownCategories,
    taxCategory,
    taxNameOf,
    taxNames,
} from './vat-categories.ts'

/** The names for a message. */
function quotedTaxNames(): string {
    return taxNames.map((name) => `"${name}"`).join(', ')
}

/** The VAT of a rate alone. It must be above 0: none can have several reasons. */
function taxOfRate(
    value: number,
    path: string,
    report: ReportMistake,
): ReadTax | undefined {
    if (value === 0) {
        report(
            path,
            `A VAT rate of 0 needs its reason. Use a name instead: ${quotedTaxNames()}`,
        )
        return undefined
    }
    if (value > 0 && value < 1) {
        const percent = Number((value * 100).toPrecision(12))
        report(
            path,
            `The VAT rate is a percentage: ${percent} instead of ${value}`,
        )
        return undefined
    }
    const rate = readDecimal(value, path, report)
    return rate && readTax('S', rate)
}

/** The category that a wrong text was probably meant to be, as a question. */
function categoryHint(value: unknown, standard?: InvoiceTaxCategory): string {
    if (typeof value !== 'string') return ''
    const text = value.trim()
    const code = taxCategory(text.toUpperCase())
    const name =
        code === undefined
            ? closestName(text.replaceAll(/[\s_]+/gu, '-'), taxNames)
            : (taxNameOf(code) ?? standard)
    return name === undefined ? '' : `Did you mean "${name}"?`
}

/** The same for the short form, which may be a rate, too. */
function taxHint(value: unknown): string {
    if (typeof value !== 'string') return ''
    const rate = /^([1-9]\d*(?:[.,]\d+)?)(?:\s*%)?$/u.exec(value.trim())?.[1]
    return rate === undefined
        ? categoryHint(value)
        : `Did you mean ${rate.replace(',', '.')}?`
}

function readTax(
    category: InvoiceTaxCategory,
    rate: Decimal,
    exemptionReason?: string,
    exemptionReasonCode = exemptionCodes[category],
): ReadTax {
    return {
        rate,
        tax: Object.freeze({
            category,
            rate: rate.text,
            exemptionReason,
            exemptionReasonCode,
        }),
    }
}

function invoiceTax(
    value: TaxValue,
    path: string,
    report: ReportMistake,
): ReadTax | undefined {
    if (typeof value === 'number') return taxOfRate(value, path, report)
    if (typeof value === 'string' && taxNames.includes(value))
        return invoiceTax({ category: value }, path, report)
    if (typeof value !== 'object' || value === null) {
        report(
            path,
            expected(
                `a VAT rate in percent, such as 19, or one of the names ${quotedTaxNames()}`,
                value,
                taxHint(value),
            ),
        )
        return undefined
    }
    const input = inputObject(value, 'tax', path, report)
    if (input === undefined) return undefined
    const category = taxCategory(input.category)
    if (category === undefined)
        report(
            `${path}.category`,
            expected(
                knownCategories(),
                input.category,
                categoryHint(input.category, 'S'),
            ),
        )
    const reasonCode = optionalText(
        input.exemptionReasonCode,
        `${path}.exemptionReasonCode`,
        report,
    )
    const isFree = category !== undefined && category !== 'S'
    const rate = readDecimal(
        input.rate === undefined && isFree ? 0 : input.rate,
        `${path}.rate`,
        report,
    )
    const exemptionReason = optionalText(
        input.exemptionReason,
        `${path}.exemptionReason`,
        report,
    )
    if (category === undefined || rate === undefined) return undefined
    return readTax(category, rate, exemptionReason, reasonCode)
}

export function defaultTax(
    value: TaxValue | undefined,
    report: ReportMistake,
): DefaultTax {
    const given = value !== undefined
    return { given, read: given ? invoiceTax(value, 'tax', report) : undefined }
}

/** Whether two values of an input are the same VAT, however they are written. */
export function isSameTax(
    value: TaxValue | undefined,
    other: TaxValue | undefined,
): boolean {
    if (value === undefined || other === undefined) return false
    const [first, second] = [value, other].map((each) => {
        const read = invoiceTax(each, 'tax', () => undefined)
        return read && JSON.stringify(read.tax)
    })
    return first !== undefined && first === second
}

/** The VAT of the line, allowance or charge at `path`, or else that of the invoice. */
export function itemTax(
    value: TaxValue | undefined,
    path: string,
    { given, read }: DefaultTax,
    report: ReportMistake,
): ReadTax | undefined {
    if (value !== undefined) return invoiceTax(value, `${path}.tax`, report)
    if (!given) {
        report(
            `${path}.tax`,
            `No VAT for ${path}: set ${path}.tax, or tax of the invoice for every line, allowance and charge without its own`,
        )
    }
    return read
}

/** Combine reasons from lines, allowances and charges sharing the same VAT breakdown. */
function combineTax(
    group: InvoiceTax,
    tax: InvoiceTax,
    path: string,
    report: ReportMistake,
): InvoiceTax {
    const { exemptionReason, exemptionReasonCode } = tax
    if (
        exemptionReason !== undefined &&
        group.exemptionReason !== undefined &&
        exemptionReason !== group.exemptionReason
    ) {
        report(
            `${path}.exemptionReason`,
            'Use one exemption reason per VAT breakdown',
        )
    }
    if (
        exemptionReasonCode !== undefined &&
        group.exemptionReasonCode !== undefined &&
        exemptionReasonCode !== group.exemptionReasonCode
    ) {
        report(
            `${path}.exemptionReasonCode`,
            'Use one exemption reason code per VAT breakdown',
        )
    }
    if (exemptionReason === undefined && exemptionReasonCode === undefined)
        return group
    return Object.freeze({
        ...group,
        exemptionReason: group.exemptionReason ?? exemptionReason,
        exemptionReasonCode: group.exemptionReasonCode ?? exemptionReasonCode,
    })
}

/** The VAT breakdown group of a tax: its category and rate. */
function taxGroupKey({ category, rate }: InvoiceTax): string {
    return `${category}/${rate}`
}

/** The net amount so far in the VAT breakdown of a tax. */
export function netCentsOf(groups: TaxGroups, tax: InvoiceTax): bigint {
    return groups.get(taxGroupKey(tax))?.taxableCents ?? 0n
}

/** Adds the net amount of the line, allowance or charge at `path` to its breakdown. */
export function addToGroup(
    groups: TaxGroups,
    { tax, rate }: ReadTax,
    cents: bigint,
    path: string,
    report: ReportMistake,
): void {
    const key = taxGroupKey(tax)
    const group = groups.get(key)
    groups.set(key, {
        rate,
        tax: group ? combineTax(group.tax, tax, path, report) : tax,
        taxableCents: (group?.taxableCents ?? 0n) + cents,
    })
}

/** The VAT breakdown, whose amounts are rounded once, and their sum. */
export function taxBreakdown(groups: TaxGroups) {
    let taxTotal = 0n
    const subtotals = Array.from(
        groups.values(),
        ({ tax, rate, taxableCents }): InvoiceTaxSubtotal => {
            const cents = roundDecimal(
                taxableCents * rate.units,
                100n * rate.divisor,
            )
            taxTotal += cents
            return Object.freeze({
                tax,
                taxableAmount: decimalAmount(taxableCents),
                taxAmount: decimalAmount(cents),
            })
        },
    )
    return { taxTotal, subtotals: Object.freeze(subtotals) }
}
