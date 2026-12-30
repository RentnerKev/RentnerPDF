import type { TextAttributes, ViewAttributes } from './props.types.ts'

/** Makes the boxes and texts of a field for one of the runtimes. */
export interface FieldBuilder<TNode, TBox extends TNode> {
    readonly view: (
        attributes: ViewAttributes,
        children: readonly TNode[],
    ) => TBox
    readonly text: (attributes: TextAttributes, content: string) => TNode
}

/** The props of a field, sorted by where they belong. */
export interface FieldParts {
    /** The definition of the field. */
    readonly field: Readonly<Record<string, unknown>>
    /** The look of its box. */
    readonly box: ViewAttributes
    /** What belongs to the field together with its label. */
    readonly outer: ViewAttributes
}
