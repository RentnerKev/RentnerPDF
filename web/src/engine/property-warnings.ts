// `UNKNOWN_PROPERTY` warnings, made from what the components and factories
// found (`components/unknown-properties.ts`).
import { propertyNames } from '../components/property-names.ts'
import type {
    ComponentName,
    UnknownElement,
} from '../components/Types/unknown-properties.types.ts'
import { unknownElements } from '../components/unknown-properties.ts'
import type { SourceLocation } from '../jsx/Types/element.types.ts'
import type { Evaluated } from '../jsx/Types/evaluate.types.ts'
import { toRenderResult } from './render-result.ts'
import type { BackendRenderResult } from './Types/backend.types.ts'
import type { SourceLocator } from './Types/errors.types.ts'
import type {
    RenderResult,
    RenderWarning,
} from './Types/render-result.types.ts'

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

/** The property of `component` that was probably meant by `name`. */
function suggestionFor(
    component: ComponentName,
    name: string,
): string | undefined {
    const typed = name.toLowerCase()
    const candidates = propertyNames[component].split(' ')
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

function propertyWarning(
    component: ComponentName,
    name: string,
    path: string,
    source: SourceLocation | undefined,
): RenderWarning {
    const isEvent = /^on[A-Z]/.test(name)
    const suggestion = isEvent ? undefined : suggestionFor(component, name)
    return {
        code: 'UNKNOWN_PROPERTY',
        message: isEvent
            ? `<${component}> ignores \`${name}\`, because a PDF has no events`
            : `<${component}> ignores \`${name}\`, which is none of its properties`,
        // The document itself has no path.
        ...(path === '' ? {} : { path }),
        ...(suggestion === undefined ? {} : { suggestion }),
        ...(source === undefined ? {} : { source }),
    }
}

/**
 * The warnings for the elements with unknown properties. A property that
 * repeats, for example in every row of a table, is reported once per
 * component, at its first element.
 */
export function propertyWarnings(
    elements: Iterable<UnknownElement>,
    locate?: SourceLocator,
): RenderWarning[] {
    const warnings = new Map<string, RenderWarning>()
    for (const { component, names, path } of elements) {
        for (const name of names) {
            const key = `${component} ${name}`
            if (warnings.has(key)) continue
            warnings.set(
                key,
                propertyWarning(component, name, path, locate?.(path)),
            )
        }
    }
    return [...warnings.values()]
}

/**
 * Reads the results of an evaluated document, with its unknown properties.
 * The reader keeps the document only if an element has unknown properties,
 * so that a render does not hold on to it.
 */
export function documentResult({
    document,
    locate,
}: Evaluated): (result: BackendRenderResult) => RenderResult {
    const unknown = unknownElements(document)
    return (result) =>
        toRenderResult(result, propertyWarnings(unknown, locate), locate)
}
