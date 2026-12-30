// The boxes and texts of a form field with its label, for both runtimes and
// the factory.
import type { Field, FieldOption } from '../ir/ir.generated.ts'
import { fieldParts, invalidField } from './field-parts.ts'
import { FIELD } from './field-symbol.ts'
import type { FieldBuilder } from './Types/field-node.types.ts'
import type {
    FieldLabelAttributes,
    TextAttributes,
    ViewAttributes,
} from './Types/props.types.ts'

// The last class of a property wins, so the classes of a document can change
// each of these. The spaces grow with the text.
const ABOVE = 'flex flex-col gap-[0.25em] break-inside-avoid'
const BESIDE = 'flex items-baseline gap-[0.5em] break-inside-avoid'
const CHOICES = 'flex flex-col gap-[0.25em]'

type Definition = Readonly<Record<string, unknown>>

function joined(...classNames: readonly (string | undefined)[]): string {
    return classNames.filter(Boolean).join(' ')
}

/** Whether `children` show nothing, so a button shows its label. */
export function isEmpty(children: unknown): boolean {
    return Array.isArray(children)
        ? children.every(isEmpty)
        : children === undefined ||
              children === null ||
              children === '' ||
              typeof children === 'boolean'
}

function boxOf(attributes: ViewAttributes, field: Definition): ViewAttributes {
    const own: ViewAttributes & { readonly [FIELD]: Definition } = {
        ...attributes,
        [FIELD]: field,
    }
    return own
}

/**
 * The label of a single field is only for the eye: the field tells it to
 * assistive technology.
 */
const FOR_THE_EYE: TextAttributes = { role: 'artifact' }

/** The choices of a radio group, each with its text beside it. */
function choices<TNode, TBox extends TNode>(
    field: Definition,
    attributes: ViewAttributes,
    build: FieldBuilder<TNode, TBox>,
): TBox {
    const { options, value, label, checked, ...shared } = field
    // The engine only sees the choices, which have labels of their own.
    if (label === undefined) {
        throw invalidField(
            'radio',
            '`label` is missing; it says what to choose',
        )
    }
    if (!Array.isArray(options) || options.length === 0) {
        throw invalidField('radio', '`options` needs at least one choice')
    }
    if (checked !== undefined) {
        throw invalidField(
            'radio',
            '`checked` is for a single choice; with `options`, `value` names the selected one',
        )
    }
    const all = (options as readonly FieldOption[]).map((option) =>
        typeof option === 'string' ? { value: option, label: option } : option,
    )
    if (value !== undefined && !all.some((choice) => choice.value === value)) {
        throw invalidField(
            'radio',
            `no option has the value ${JSON.stringify(value)}`,
        )
    }
    const className = joined(CHOICES, attributes.className)
    return build.view(
        { ...attributes, className },
        all.map((choice) => {
            // Nothing else, because an option can come from data with more.
            const own = {
                ...shared,
                value: choice.value,
                label: choice.label,
                groupLabel: label,
            }
            const isSelected = choice.value === value
            return build.view({ className: BESIDE }, [
                build.view(
                    boxOf({}, isSelected ? { ...own, checked: true } : own),
                    [],
                ),
                build.text(FOR_THE_EYE, choice.label),
            ])
        }),
    )
}

/**
 * The field of `props` with its label. `content` is what a button shows; the
 * engine explains that the other fields have none.
 */
export function fieldNode<TNode, TBox extends TNode>(
    type: Field['type'],
    props: object,
    build: FieldBuilder<TNode, TBox>,
    content: readonly TNode[] = [],
): TBox {
    const { field, box, outer } = fieldParts(type, props)
    const { hideLabel, classNames } = props as FieldLabelAttributes
    const isGroup = 'options' in field && type === 'radio'
    if (type === 'radio' && !isGroup && field.value === undefined) {
        throw invalidField(
            type,
            'a choice needs its `value`; for a whole group, set `options`',
        )
    }
    if (isGroup && !isEmpty(content)) {
        throw invalidField(
            type,
            'a group shows its `options` and has no other content',
        )
    }
    const hasLabel = type !== 'button' && hideLabel !== true
    // With nothing around it, the field is a single box.
    const isAlone = !hasLabel && classNames?.root === undefined
    const attributes = isAlone ? { ...outer, ...box } : box
    const control = isGroup
        ? choices(field, attributes, build)
        : build.view(boxOf(attributes, field), content)
    if (isAlone) return control
    const isBeside = type === 'checkbox' || (type === 'radio' && !isGroup)
    const className = joined(isBeside ? BESIDE : ABOVE, classNames?.root)
    if (!hasLabel) return build.view({ ...outer, className }, [control])
    // Nothing else says what the choices of a group are about.
    const role = isGroup ? undefined : FOR_THE_EYE
    const label = build.text(
        { ...role, className: classNames?.label },
        field.label as string,
    )
    return build.view(
        { ...outer, className },
        isBeside ? [control, label] : [label, control],
    )
}
