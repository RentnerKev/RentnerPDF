import { jsx } from '../jsx-runtime.ts'
import type { PdfElement, PdfNode } from '../jsx/Types/element.types.ts'
import { Text, View } from './components.ts'
import { fieldParts, isEmpty } from './field-parts.ts'
import type {
    ButtonFieldProps,
    CheckboxFieldProps,
    ListFieldProps,
    RadioFieldProps,
    SelectFieldProps,
    TextFieldProps,
} from './Types/props.types.ts'

/**
 * A text that the reader of the PDF can fill in, with several lines if it is
 * `multiline`. `className` styles the box and the text; without a width, it
 * fills its container like a `View`.
 */
export function TextField(props: TextFieldProps): PdfElement {
    return jsx(View, fieldParts('text', props))
}

/** A box that the reader of the PDF can tick. Its text is a `Text` next to it. */
export function CheckboxField(props: CheckboxFieldProps): PdfElement {
    return jsx(View, fieldParts('checkbox', props))
}

/**
 * One choice of a group, of which one can be selected. The choices of a group
 * have the same `name`.
 */
export function RadioField(props: RadioFieldProps): PdfElement {
    return jsx(View, fieldParts('radio', props))
}

/** One of several `options` in a list that opens; `editable` allows other values. */
export function SelectField(props: SelectFieldProps): PdfElement {
    return jsx(View, fieldParts('select', props))
}

/** A list that shows several `options` at once, of which one or, if `multiple`, more are selected. */
export function ListField(props: ListFieldProps): PdfElement {
    return jsx(View, fieldParts('list', props))
}

/**
 * A button that resets the form or sends its values to an address. It shows
 * its children, or its `label` without any.
 */
export function ButtonField(props: ButtonFieldProps<PdfNode>): PdfElement {
    const children = isEmpty(props.children)
        ? jsx(Text, { children: props.label })
        : props.children
    return jsx(View, { ...fieldParts('button', props), children })
}
