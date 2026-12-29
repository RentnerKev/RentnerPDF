import { RentnerPdfError } from '../engine/errors.ts'
import type { TextPart } from '../ir/ir.generated.ts'
import type { SourceLocation } from '../jsx/Types/element.types.ts'
import { datasetOf } from './dataset.ts'
import type { LinkAttributes, TextAttributes } from './Types/props.types.ts'

/** Resolves the aliases to the destination used by both block and inline links. */
export function linkDestination({ href, src }: LinkAttributes): string {
    const destination = href ?? src
    if (destination === undefined) {
        throw new RentnerPdfError(
            'INVALID_DOCUMENT',
            '<Link> requires href or src',
        )
    }
    return destination
}

/** The attributes an inline run can carry in either authoring runtime. */
export function inlineTextFields(
    attributes: TextAttributes | LinkAttributes,
    name: 'Text' | 'Link',
    source?: SourceLocation,
): Omit<Extract<TextPart, { t: 'span' }>, 't' | 'text'> {
    const given: Partial<Record<keyof LinkAttributes, unknown>> = attributes
    for (const prop of [
        'id',
        'bookmark',
        'marker',
        'dir',
        'alt',
        'background',
    ] as const) {
        if (given[prop] !== undefined) {
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                `<${name}> does not accept \`${prop}\` inside <Text>`,
                undefined,
                source === undefined ? undefined : { source },
            )
        }
    }
    const { className, style, role, lang } = attributes
    const dataset = datasetOf(attributes)
    return {
        ...(className === undefined ? {} : { className }),
        ...(style === undefined ? {} : { style }),
        ...(role === undefined ? {} : { role }),
        ...(lang === undefined ? {} : { lang }),
        ...(dataset === undefined ? {} : { dataset }),
    }
}
