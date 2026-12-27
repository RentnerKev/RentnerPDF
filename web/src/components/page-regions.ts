// What `Header` and `Footer` mean, shared by both JSX paths: they are the
// page's `header` and `footer`, or those of a variant, around a `View`.
import { RentnerPdfError } from '../engine/errors.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type { SourceLocation } from '../jsx/Types/element.types.ts'
import type { PageVariantName } from './Types/props.types.ts'

/** Whether children are none: nullish, booleans and blank strings. */
export function hasNoChildren(children: unknown): boolean {
    if (typeof children === 'string') return /^\s*$/.test(children)
    if (Array.isArray(children)) return children.every(hasNoChildren)
    return (
        children === null ||
        children === undefined ||
        typeof children === 'boolean'
    )
}

/** The pages of `on`, checked for callers without types. */
export function regionVariant(
    name: 'Header' | 'Footer',
    on: unknown,
    source?: SourceLocation,
): PageVariantName | undefined {
    const variant = pageVariantNames.find((known) => known === on)
    if (variant === undefined && on !== undefined) {
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            `\`on\` of <${name}> is "first", "last", "odd" or "even"; leave it out for every page`,
            undefined,
            source === undefined ? undefined : { source },
        )
    }
    return variant
}
