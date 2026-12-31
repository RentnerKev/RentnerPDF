// The name that was probably meant by a wrong one, for example `lang` by
// `language`: for the properties of components and the fields of an invoice.

/** The number of letters to change, add or remove between two names. */
function distance(a: string, b: string): number {
    let row = Array.from({ length: b.length + 1 }, (_, index) => index)
    for (const [index, letter] of Array.from(a).entries()) {
        const next = [index + 1]
        for (let column = 0; column < b.length; column++) {
            next.push(
                Math.min(
                    (next[column] ?? 0) + 1,
                    (row[column + 1] ?? 0) + 1,
                    (row[column] ?? 0) + (letter === b[column] ? 0 : 1),
                ),
            )
        }
        row = next
    }
    return row[b.length] ?? 0
}

/** The one of `candidates` that is close to `name`, regardless of case. */
export function closestName(
    name: string,
    candidates: readonly string[],
): string | undefined {
    const typed = name.toLowerCase()
    const exact = candidates.find(
        (candidate) => candidate.toLowerCase() === typed,
    )
    if (exact !== undefined) return exact
    // `language` means `lang`, and `class` means `className`.
    const extended = candidates.find((candidate) => {
        const other = candidate.toLowerCase()
        return (
            Math.min(typed.length, other.length) > 2 &&
            (typed.startsWith(other) || other.startsWith(typed))
        )
    })
    if (extended !== undefined) return extended
    let closest: string | undefined
    let limit = typed.length < 5 ? 1 : 2
    for (const candidate of candidates) {
        // Longer names cannot be close, whatever their length.
        if (typed.length > candidate.length + limit) continue
        const edits = distance(typed, candidate.toLowerCase())
        if (edits <= limit) {
            closest = candidate
            limit = edits - 1
        }
    }
    return closest
}
