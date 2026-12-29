// The VAT of an invoice: what its input says, and the breakdown by category
// and rate.
import { decimalAmount, readDecimal, roundDecimal } from './decimal.ts'
import { inputObject, optionalText } from './input.ts'
import { expected } from './issues.ts'
import type {
    InvoiceTax,
    InvoiceTaxInput,
    InvoiceTaxSubtotal,
} from './Types/invoice.types.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { DefaultTax, ReadTax, TaxGroups } from './Types/tax.types.ts'

function invoiceTax(
    value: InvoiceTaxInput,
    path: string,
    report: ReportMistake,
): ReadTax | undefined {
    const input = inputObject(value, 'tax', path, report)
    if (input === undefined) return undefined
    const { category } = input
    const known =
        category === 'S' ||
        category === 'Z' ||
        category === 'E' ||
        category === 'AE'
    if (!known) {
        report(
            `${path}.category`,
            expected(
                'VAT category "S" (standard rate), "Z" (zero rate), "E" (exempt) or "AE" (reverse charge)',
                category,
            ),
        )
    }
    const reasonCode = optionalText(
        input.exemptionReasonCode,
        `${path}.exemptionReasonCode`,
        report,
    )
    const rate = readDecimal(input.rate, `${path}.rate`, report)
    const exemptionReason = optionalText(
        input.exemptionReason,
        `${path}.exemptionReason`,
        report,
    )
    if (!known || rate === undefined) return undefined
    return {
        rate,
        tax: Object.freeze({
            category,
            rate: rate.text,
            exemptionReason,
            exemptionReasonCode:
                reasonCode ?? (category === 'AE' ? 'VATEX-EU-AE' : undefined),
        }),
    }
}

export function defaultTax(
    value: InvoiceTaxInput | undefined,
    report: ReportMistake,
): DefaultTax {
    const given = value !== undefined
    return { given, read: given ? invoiceTax(value, 'tax', report) : undefined }
}

/** The VAT of the line, allowance or charge at `path`, or else that of the invoice. */
export function itemTax(
    value: InvoiceTaxInput | undefined,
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
