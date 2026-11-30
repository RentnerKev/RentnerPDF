import type {
    ElementNode,
    IrDocument,
    IrNode,
    TableColumnIr,
    TableNode,
    TextNode,
} from './Types/ir.types.ts'
import type { NodeProps, TableProps } from './Types/factories.types.ts'

/**
 * Factories that stand in for the JSX runtime: they create IR-shaped
 * objects directly, so no conversion walk is needed before encoding.
 */

export function document(
    title: string | undefined,
    pages: ElementNode[],
): IrDocument {
    return { v: 1, meta: { title }, pages }
}

export function page(props: NodeProps, children: IrNode[]): ElementNode {
    return {
        t: 'page',
        cls: props.className,
        style: props.style,
        role: props.role,
        c: children,
    }
}

export function view(props: NodeProps, children: IrNode[]): ElementNode {
    return {
        t: 'view',
        cls: props.className,
        style: props.style,
        role: props.role,
        c: children,
    }
}

export function text(props: NodeProps, content: string): TextNode {
    return {
        t: 'text',
        cls: props.className,
        style: props.style,
        role: props.role,
        x: content,
    }
}

/**
 * Extracts the bound columns from the row objects (column-major). Number
 * columns become integer columns (minor units), everything else text.
 */
export function table<Row>(props: TableProps<Row>): TableNode {
    const rows = props.data
    const cols: TableColumnIr[] = []
    for (const column of props.columns) {
        const key = column.key
        const isInt = rows.length > 0 && typeof rows[0]![key] === 'number'
        const values: unknown[] = rows.map((row) => row[key])
        cols.push({
            h: column.header,
            w: column.width,
            a: column.align,
            s: isInt ? undefined : (values as string[]),
            i: isInt ? (values as number[]) : undefined,
        })
    }
    return { t: 'table', cls: props.className, style: props.style, cols }
}
