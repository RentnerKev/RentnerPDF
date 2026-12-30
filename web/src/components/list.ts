import type {
    ListAttributes,
    ListItemAttributes,
    ViewAttributes,
} from './Types/props.types.ts'
import type { ItemEntryKind } from './Types/list.types.ts'
import { forwardUnknown } from './unknown-properties.ts'

/** Room for the marker in front of the items: up to two digits with a dot. */
const MARKER_ROOM_EM = 2
const DIGIT_EM = 0.65

/** The children of an array or a fragment, or the only child itself. */
function* leaves(children: unknown, fragment: unknown): Generator {
    if (Array.isArray(children)) {
        for (const child of children as unknown[]) {
            yield* leaves(child, fragment)
        }
        return
    }
    if (typeof children === 'object' && children !== null) {
        const { type, props } = children as {
            type?: unknown
            props?: { children?: unknown }
        }
        if (type !== undefined && type === fragment) {
            yield* leaves(props?.children, fragment)
            return
        }
    }
    yield children
}

function countItems(children: unknown, fragment: unknown): number {
    let count = 0
    for (const child of leaves(children, fragment)) {
        if (typeof child === 'object' && child !== null) count += 1
    }
    return count
}

/** Whether the classes or the style set a gap that only a flex box has. */
function hasGap({ className = '', style }: ViewAttributes): boolean {
    if (/(?:^|\s)columns-/.test(className)) return false
    return (
        /(?:^|\s)gap-/.test(className) ||
        style?.gap !== undefined ||
        style?.rowGap !== undefined
    )
}

/**
 * The view of a list: markers and the room for them, which `className` can
 * change. `children` are the items, for the room that long numbers need, also
 * in a `fragment` of the runtime.
 */
export function listParts(
    props: ListAttributes & { readonly children?: unknown },
    fragment?: unknown,
) {
    const { ordered = false, className, children, ...attributes } = props
    const last = (props.start ?? 1) + countItems(children, fragment) - 1
    const digits = ordered ? String(last).length : 1
    const room = MARKER_ROOM_EM + Math.max(0, digits - 2) * DIGIT_EM
    return {
        ...attributes,
        ...forwardUnknown('List', props),
        role: 'list' as const,
        className: [
            ordered ? 'list-decimal' : 'list-disc',
            `ps-[${room}em]`,
            hasGap(props) && 'flex flex-col',
            className,
        ]
            .filter(Boolean)
            .join(' '),
    }
}

/** The attributes of the view of a list item. */
export function listItemParts(attributes: ListItemAttributes): ViewAttributes {
    return { ...attributes, role: 'listitem' }
}

/**
 * Whether a list item has a string or number of its own, also in arrays and
 * fragments. `<Text>` and `<Link>` next to it belong to that text.
 */
export function hasOwnText(children: unknown, fragment: unknown): boolean {
    for (const child of leaves(children, fragment)) {
        if (
            typeof child === 'string'
                ? /\S/.test(child)
                : typeof child === 'number' || typeof child === 'bigint'
        ) {
            return true
        }
    }
    return false
}

/**
 * Groups what a list item contains: text between other nodes becomes a
 * paragraph. A note belongs to the text before it, else to the item.
 */
export function itemContent<Entry, Node>(
    entries: readonly Entry[],
    kindOf: (entry: Entry) => ItemEntryKind,
    nodeOf: (entry: Entry) => Node,
    paragraphOf: (entries: readonly Entry[]) => Node,
): Node[] {
    const nodes: Node[] = []
    let paragraph: Entry[] = []
    let hasText = false
    function endParagraph(): void {
        if (hasText) nodes.push(paragraphOf(paragraph))
        paragraph = []
        hasText = false
    }
    for (const entry of entries) {
        const kind = kindOf(entry)
        if (
            kind === 'text' ||
            kind === 'blank' ||
            (kind === 'note' && hasText)
        ) {
            paragraph.push(entry)
            hasText ||= kind === 'text'
            continue
        }
        if (kind === 'node') endParagraph()
        nodes.push(nodeOf(entry))
    }
    endParagraph()
    return nodes
}
