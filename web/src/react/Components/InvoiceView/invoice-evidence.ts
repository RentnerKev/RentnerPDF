// Collects what the pages say about the values of the invoice data.
import { isShortValue } from './invoice-compared-values.ts'
import { tokenRange } from './invoice-page-labels.ts'
import { foldInvoiceText, pagePlace } from './invoice-page-text.ts'
import {
    accountPlaces,
    identifierPlaces,
    namePlaces,
} from './invoice-page-values.ts'
import type {
    Evidence,
    InvoiceComparedValue,
    PageValues,
} from './Types/invoice-comparison.types.ts'

/** The places where a value stands on its own on a page. */
function foundPlaces(
    { page, tokens }: PageValues,
    value: InvoiceComparedValue,
    wanted: string,
    evidence: Evidence,
): void {
    function place(range: readonly [number, number]) {
        return pagePlace(page, ...range)
    }
    switch (value.kind) {
        case 'amount':
        case 'rate':
        case 'date':
            for (const token of tokens[value.kind]) {
                const shown = [token, token.grouped].find((each) =>
                    each?.readings.includes(wanted),
                )
                if (shown)
                    (shown.readings.length === 1
                        ? evidence.found
                        : evidence.ambiguous
                    ).push(place(tokenRange(shown)))
            }
            return
        case 'account':
            evidence.found.push(
                ...accountPlaces(page, foldInvoiceText(value.value)).map(place),
            )
            return
        case 'identifier':
            evidence.found.push(
                ...identifierPlaces(page, foldInvoiceText(value.value)).map(
                    place,
                ),
            )
            return
        case 'name':
            evidence.found.push(
                ...namePlaces(page, foldInvoiceText(value.value)).map(place),
            )
    }
}

/** What the labels and the text of the pages say about a value. */
export function evidenceOf(
    pages: readonly PageValues[],
    values: readonly InvoiceComparedValue[],
    wanted: ReadonlyMap<InvoiceComparedValue, string>,
    value: InvoiceComparedValue,
): Evidence {
    const evidence: Evidence = {
        same: [],
        differs: [],
        mayDiffer: [],
        ambiguous: [],
        found: [],
    }
    const own = wanted.get(value)!
    const others = values.filter(
        (other) => other !== value && other.kind === value.kind,
    )
    for (const page of pages) {
        for (const {
            label,
            place,
            readings,
            further = [],
        } of page.labelled.get(value.kind) ?? []) {
            if (!value.target || !label.names.includes(value.target)) continue
            const shown = [
                { place, readings },
                ...further.map((token) => ({
                    place: pagePlace(page.page, ...tokenRange(token)),
                    readings: token.readings,
                })),
            ]
            const same = shown.find((each) => each.readings.includes(own))
            if (same) {
                ;(same.readings.length === 1
                    ? evidence.same
                    : evidence.ambiguous
                ).push(same.place)
                continue
            }
            // A value of another field that the label can name, or that a
            // common label sits beside, is no difference.
            const named = others.filter(
                (other) =>
                    (other.target && label.names.includes(other.target)) ||
                    label.isGeneric,
            )
            if (
                named.some((other) =>
                    shown.some((each) =>
                        each.readings.includes(wanted.get(other) ?? '\0'),
                    ),
                )
            )
                continue
            const isShared = others.some(
                (other) =>
                    other.target !== undefined &&
                    label.names.includes(other.target),
            )
            // A difference names the dates that the label compared, and
            // the plain reading of an amount.
            ;(isShared || label.isGeneric
                ? evidence.mayDiffer
                : evidence.differs
            ).push(
                ...(value.kind === 'date' ? shown : shown.slice(0, 1)).map(
                    (each) => each.place,
                ),
            )
        }
        if (!isShortValue(value.kind, own))
            foundPlaces(page, value, own, evidence)
    }
    return evidence
}
