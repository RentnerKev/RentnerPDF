// The components of form fields: a box with the definition of its field.
import type { Field } from '../ir/ir.generated.ts'
import { FIELD } from './field-symbol.ts'
import { propertyNames } from './property-names.ts'
import type { ViewAttributes } from './Types/props.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

/**
 * The properties of a field that belong to its box. The engine explains that
 * only a button has children.
 */
const BOX = 'className style dataset id bookmark marker lang dir children'

/** The component of each type of field. */
const components = {
    text: 'TextField',
    checkbox: 'CheckboxField',
    radio: 'RadioField',
    select: 'SelectField',
    list: 'ListField',
    button: 'ButtonField',
} as const

/** Whether `children` show nothing, so a button shows its label. */
export function isEmpty(children: unknown): boolean {
    return Array.isArray(children)
        ? children.every(isEmpty)
        : children === undefined ||
              children === null ||
              children === '' ||
              typeof children === 'boolean'
}

/**
 * The props of the `View` that is a field, for both runtimes and the factory.
 * The engine checks the values.
 */
export function fieldParts(
    type: Field['type'],
    props: object,
): ViewAttributes & { readonly [FIELD]: object } {
    const component = components[type]
    const own = propertyNames[component].split(' ')
    const boxed = BOX.split(' ')
    const field: Record<string, unknown> = { type }
    const box: Record<string, unknown> = {
        ...forwardUnknown(component, props),
    }
    for (const [name, value] of Object.entries(props)) {
        if (value === undefined) continue
        if (boxed.includes(name) || name.startsWith('data-')) {
            box[name] = value
        } else if (own.includes(name)) {
            field[name] = value
        }
    }
    return { ...box, [FIELD]: field }
}
