import type { ReportMistake } from './issue.types.ts'
import type { DefaultTax, TaxGroups } from './tax.types.ts'

/** What the lines, allowances and charges of an invoice share. */
export interface ItemContext {
    readonly invoiceTax: DefaultTax
    /** The amounts by VAT, to which each of them adds its own. */
    readonly groups: TaxGroups
    readonly report: ReportMistake
}

/** One line, allowance or charge with its amount. */
export interface ReadItem<Item> {
    readonly item: Item
    readonly cents: bigint
}

/** The items of a list without wrong ones, and the sum of their amounts. */
export interface ReadItems<Item> {
    readonly items: readonly Item[]
    readonly cents: bigint
    /** False if an amount is missing in the sum, because its item is wrong. */
    readonly complete: boolean
}
