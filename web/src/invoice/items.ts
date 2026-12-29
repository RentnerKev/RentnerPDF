// Reads the lists of an invoice: its lines, allowances and charges.
import { inputArray } from './input.ts'
import type { ReportMistake } from './Types/issue.types.ts'
import type { ReadItem, ReadItems } from './Types/items.types.ts'

/** Reads one item, or returns undefined after reporting what is wrong. */
type Read<Input, Item> = (
    value: Input,
    path: string,
    index: number,
) => ReadItem<Item> | undefined

/** Most lines have no allowances and charges, so they share this result. */
const none: ReadItems<never> = Object.freeze({
    items: Object.freeze([]),
    cents: 0n,
    complete: true,
})

/** Reads each item of a list and adds up the amounts. */
export function readItems<Input, Item>(
    value: readonly Input[],
    path: string,
    report: ReportMistake,
    read: Read<Input, Item>,
): ReadItems<Item> {
    const values = inputArray(value, path, report)
    if (values === undefined) return { ...none, complete: false }
    const items: Item[] = []
    let cents = 0n
    for (const [index, entry] of values.entries()) {
        const result = read(entry, `${path}[${index}]`, index)
        if (result === undefined) continue
        items.push(result.item)
        cents += result.cents
    }
    return {
        items: Object.freeze(items),
        cents,
        complete: items.length === values.length,
    }
}

export function optionalItems<Input, Item>(
    value: readonly Input[] | undefined,
    path: string,
    report: ReportMistake,
    read: Read<Input, Item>,
): ReadItems<Item> {
    return value === undefined ? none : readItems(value, path, report, read)
}
