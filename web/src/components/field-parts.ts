// Sorts the props of a form field: its definition, its box and what is
// around them.
import { RentnerPdfError } from '../engine/errors.ts'
import type { Field } from '../ir/ir.generated.ts'
import { propertyNames } from './property-names.ts'
import type { FieldParts } from './Types/field-node.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

/** The properties that belong to the box of the field. */
const BOX = 'className style dataset'
/** The properties that a field shares with its label. */
const OUTER = 'id bookmark marker lang dir'
/** The properties that say how the label is drawn. */
const LABEL = 'hideLabel classNames children'

/** The component of each type of field. */
const components = {
    text: 'TextField',
    checkbox: 'CheckboxField',
    radio: 'RadioField',
    select: 'SelectField',
    list: 'ListField',
    button: 'ButtonField',
} as const

/** The error for props that make no field. */
export function invalidField(
    type: Field['type'],
    message: string,
): RentnerPdfError {
    return new RentnerPdfError(
        'INVALID_DOCUMENT',
        `<${components[type]}>: ${message}`,
    )
}

/** What a field has instead of a property that HTML or React has. */
function replacement(type: Field['type'], name: string): string | undefined {
    if (type === 'button') return undefined
    const isTicked = type === 'checkbox' || type === 'radio'
    if (name === 'disabled') return 'readOnly'
    if (name === 'defaultChecked' && isTicked) return 'checked'
    if (name === 'defaultValue' && type !== 'checkbox') {
        return type === 'list' ? 'values' : 'value'
    }
    return name === 'value' && type === 'list' ? 'values' : undefined
}

function checkHabit(type: Field['type'], name: string): void {
    if (name === 'multiple' && type === 'select') {
        throw invalidField(
            type,
            '`multiple` is for a <ListField>, which shows several options at once',
        )
    }
    const other = replacement(type, name)
    if (other !== undefined) {
        throw invalidField(type, `use \`${other}\` instead of \`${name}\``)
    }
}

/** Sorts the `props` of a field. The engine checks the values. */
export function fieldParts(type: Field['type'], props: object): FieldParts {
    const component = components[type]
    const own = propertyNames[component].split(' ')
    const [boxed, shared, label] = [BOX, OUTER, LABEL].map((names) =>
        names.split(' '),
    ) as [string[], string[], string[]]
    const field: Record<string, unknown> = { type }
    const box: Record<string, unknown> = {}
    const outer: Record<string, unknown> = {
        ...forwardUnknown(component, props),
    }
    for (const [name, value] of Object.entries(props)) {
        if (value === undefined || label.includes(name)) continue
        if (boxed.includes(name) || name.startsWith('data-')) {
            box[name] = value
        } else if (shared.includes(name)) {
            outer[name] = value
        } else if (own.includes(name)) {
            field[name] = value
        } else {
            checkHabit(type, name)
        }
    }
    return { field, box, outer }
}
