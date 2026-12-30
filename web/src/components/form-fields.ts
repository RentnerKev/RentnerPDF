import { jsx } from '../jsx-runtime.ts'
import type { PdfElement, PdfNode } from '../jsx/Types/element.types.ts'
import { Text, View } from './components.ts'
import { fieldNode, isEmpty } from './field-node.ts'
import type { FieldBuilder } from './Types/field-node.types.ts'
import type {
    ButtonFieldProps,
    CheckboxFieldProps,
    ListFieldProps,
    RadioFieldProps,
    SelectFieldProps,
    TextFieldProps,
} from './Types/props.types.ts'

/** The children of a field that is no button, which the engine refuses. */
function childrenOf(props: object): PdfNode[] {
    const { children } = props as { readonly children?: PdfNode }
    return children === undefined ? [] : [children]
}

const build: FieldBuilder<PdfNode, PdfElement> = {
    view: (attributes, children) => jsx(View, { ...attributes, children }),
    text: (attributes, children) => jsx(Text, { ...attributes, children }),
}

/**
 * A text that the reader of the PDF can fill in, with several lines if it is
 * `multiline`. Its `label` is above it. `className` styles the box and the
 * text; without a width, the field fills its container like a `View`.
 */
export function TextField(props: TextFieldProps): PdfElement {
    return fieldNode('text', props, build, childrenOf(props))
}

/** A box that the reader of the PDF can tick, with its `label` beside it. */
export function CheckboxField(props: CheckboxFieldProps): PdfElement {
    return fieldNode('checkbox', props, build, childrenOf(props))
}

/**
 * A group of `options`, of which one can be selected. `className` styles the
 * box around them: `flex-row gap-4` puts them side by side. Without `options`,
 * it is a single choice with its `value`; the choices of a group have the
 * same `name`.
 */
export function RadioField(props: RadioFieldProps): PdfElement {
    return fieldNode('radio', props, build, childrenOf(props))
}

/** One of several `options` in a list that opens; `editable` allows other values. */
export function SelectField(props: SelectFieldProps): PdfElement {
    return fieldNode('select', props, build, childrenOf(props))
}

/** A list that shows several `options` at once, of which one or, if `multiple`, more are selected. */
export function ListField(props: ListFieldProps): PdfElement {
    return fieldNode('list', props, build, childrenOf(props))
}

/**
 * A button that resets the form or sends its values to an address. It shows
 * its children, or its `label` without any.
 */
export function ButtonField(props: ButtonFieldProps<PdfNode>): PdfElement {
    const children = isEmpty(props.children)
        ? jsx(Text, { children: props.label })
        : props.children
    return fieldNode('button', props, build, [children])
}
