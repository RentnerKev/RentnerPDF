// Finds properties that a component does not know, such as `language` instead
// of `lang`: the type checker misses them in JavaScript and in spread props.
// The check runs for every element, so it only collects names; the warnings
// are made when a render returns some.
import { propertyNames } from './property-names.ts'
import type {
    ComponentName,
    UnknownElement,
    UnknownProperties,
} from './Types/unknown-properties.types.ts'

/** The prop that takes the unknown properties of a `TocEntry` to its `Link`. */
const FORWARDED = 'unknown-properties'
/** Marks an IR node; JSON leaves symbols out, and copies of the node keep it. */
const UNKNOWN = Symbol('unknown properties')

interface MarkedNode {
    [UNKNOWN]?: UnknownProperties
}

const known: Partial<Record<ComponentName, ReadonlySet<string>>> = {}
let hasMarkedNodes = false

/** The properties in `props` that `component` does not know, if any. */
export function unknownProperties(
    component: ComponentName,
    props: object,
): UnknownProperties | undefined {
    let names: ReadonlySet<string> | undefined
    let unknown: string[] | undefined
    for (const name in props) {
        // Most elements have nothing else.
        if (name === 'children') continue
        names ??= known[component] ??= new Set(
            `key ref ${propertyNames[component]}`.split(' '),
        )
        if (names.has(name) || name.startsWith('data-')) continue
        const value: unknown = Reflect.get(props, name)
        if (value === undefined) continue
        if (name === FORWARDED) return value as UnknownProperties
        unknown ??= []
        unknown.push(name)
    }
    return unknown && { component, names: unknown }
}

/**
 * Props for the element that `component` renders, which report the unknown
 * properties of `component` itself.
 */
export function forwardUnknown(component: ComponentName, props: object) {
    const unknown = unknownProperties(component, props)
    return unknown && { [FORWARDED]: unknown }
}

/** Marks `node`, which `component` made from `props`, if some are unknown. */
export function markUnknown<Node extends object>(
    component: ComponentName,
    props: object,
    node: Node,
): Node {
    const unknown = unknownProperties(component, props)
    if (unknown !== undefined) {
        const marked: MarkedNode = node
        marked[UNKNOWN] = unknown
        hasMarkedNodes = true
    }
    return node
}

/** The fields of an IR document that hold nodes. */
const NODE_FIELDS = [
    'header',
    'footer',
    'first',
    'odd',
    'even',
    'last',
    'columns',
    'cells',
    'pages',
    'children',
    'notes',
    'text',
]

function* markedNodes(value: unknown, path: string): Generator<UnknownElement> {
    if (typeof value !== 'object' || value === null) return
    if (Array.isArray(value)) {
        for (const [index, item] of value.entries()) {
            yield* markedNodes(item, `${path}[${index}]`)
        }
        return
    }
    const unknown = (value as MarkedNode)[UNKNOWN]
    if (unknown !== undefined) yield { ...unknown, path }
    for (const field of NODE_FIELDS) {
        yield* markedNodes(
            Reflect.get(value, field),
            path === '' ? field : `${path}.${field}`,
        )
    }
}

/** The elements of an IR document that have unknown properties. */
export function unknownElements(document: object): Iterable<UnknownElement> {
    return hasMarkedNodes ? markedNodes(document, '') : []
}
