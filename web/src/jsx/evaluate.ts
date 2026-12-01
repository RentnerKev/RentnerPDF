// Evaluates lazy JSX elements to the IR. Components run here, inside
// `render()`, so they may be `async` and may read context. Evaluation stays
// synchronous until a component returns a promise; async siblings then run
// concurrently and their results keep document order.
import { hostName } from '../components/host.ts'
import type { HostName } from '../components/Types/host.ts'
import type {
    AnchorAttributes,
    CellAttributes,
    DataTableAttributes,
    DocumentAttributes,
    ImageAttributes,
    KeepAttributes,
    LinkAttributes,
    PageAttributes,
    SvgAttributes,
    RowAttributes,
    TableAttributes,
    TextAttributes,
    ViewAttributes,
} from '../components/Types/props.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import {
    anchor,
    cell,
    document,
    image,
    keep,
    link,
    page,
    pageBreak,
    svg,
    row,
    table,
    text,
    view,
} from '../ir/factories.ts'
import type {
    CellNodeInput,
    DocumentInput,
    NodeInput,
    PageInput,
    RowNodeInput,
} from '../ir/Types/input.ts'
import { isContext, runInScope } from './context.ts'
import { Fragment, isElement } from './element.ts'
import { formatSource, hasSource, sourceOf } from './source.ts'
import type { Scope } from './Types/context.ts'
import type { PdfElement, SourceLocation } from './Types/element.ts'
import type { Evaluated, Evaluation, Item } from './Types/evaluate.ts'

type Items = Item[] | Promise<Item[]>

const ignore = (): void => undefined

/** Collects items in document order; async parts settle together. */
class Collector {
    #items: Item[] = []
    #parts: Items[] | undefined

    add(item: Item): void {
        this.#items.push(item)
    }

    addAsync(items: Promise<Item[]>): void {
        this.#parts ??= []
        this.#parts.push(this.#items, items)
        this.#items = []
    }

    /** The collection failed: pending parts must not reject unobserved. */
    abandon(): void {
        for (const part of this.#parts ?? []) {
            if (part instanceof Promise) void part.catch(ignore)
        }
    }

    result(): Items {
        if (this.#parts === undefined) return this.#items
        this.#parts.push(this.#items)
        return Promise.all(this.#parts).then((parts) => parts.flat())
    }
}

const componentName = (type: unknown): string => {
    const name = hostName(type)
    if (name !== undefined) return name
    if (typeof type !== 'function') return 'Anonymous'
    if ('displayName' in type && typeof type.displayName === 'string') {
        return type.displayName
    }
    return type.name === '' ? 'Anonymous' : type.name
}

const quote = (value: string): string =>
    JSON.stringify(value.length > 40 ? `${value.slice(0, 37)}...` : value)

const describe = (value: unknown): string => {
    if (isElement(value)) return `<${componentName(value.type)}>`
    if (typeof value === 'function') return `function ${componentName(value)}`
    if (typeof value === 'object' && value !== null) {
        return `an object with keys {${Object.keys(value).join(', ')}}`
    }
    return String(value)
}

const describeItem = (item: Item): string =>
    item.kind === 'text'
        ? `text ${quote(item.value)}`
        : `<${componentName(item.element.type)}>`

const isBlank = (value: string): boolean => /^\s*$/.test(value)

const invalid = (
    message: string,
    source: SourceLocation | undefined,
): RentnerPdfError =>
    new RentnerPdfError(
        'INVALID_DOCUMENT',
        message,
        undefined,
        source === undefined ? undefined : { source },
    )

/** Appends the element to the error's component stack, innermost first. */
const withFrame = (error: unknown, element: PdfElement): unknown => {
    if (typeof error !== 'object' || error === null) return error
    const previous =
        'componentStack' in error && typeof error.componentStack === 'string'
            ? error.componentStack
            : ''
    const name = componentName(element.type)
    const source = sourceOf(element)
    const frame =
        source === undefined
            ? `\n    in ${name}`
            : `\n    in ${name} (at ${formatSource(source)})`
    try {
        Object.defineProperty(error, 'componentStack', {
            value: previous + frame,
            writable: true,
            enumerable: true,
            configurable: true,
        })
    } catch {
        // Frozen errors keep their original properties.
    }
    return error
}

const withFrameAsync = <T>(
    promise: Promise<T>,
    element: PdfElement,
): Promise<T> =>
    promise.catch((error: unknown) => {
        throw withFrame(error, element)
    })

const childrenOf = (element: PdfElement): unknown =>
    Reflect.get(element.props, 'children')

const isList = (value: unknown): value is readonly unknown[] =>
    Array.isArray(value)

function evaluateNode(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
): Items {
    const out = new Collector()
    try {
        collect(node, scope, evaluation, out)
    } catch (error) {
        out.abandon()
        throw error
    }
    return out.result()
}

function collect(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    out: Collector,
): void {
    if (node === null || node === undefined || typeof node === 'boolean') {
        return
    }
    if (typeof node === 'string') {
        out.add({ kind: 'text', value: node })
    } else if (typeof node === 'number' || typeof node === 'bigint') {
        out.add({ kind: 'text', value: String(node) })
    } else if (isList(node)) {
        for (const child of node) collect(child, scope, evaluation, out)
    } else if (node instanceof Promise) {
        if (evaluation.sync) {
            void node.catch(ignore)
            throw invalid(
                'renderSync() cannot wait for a promise child; use render() instead',
                undefined,
            )
        }
        out.addAsync(
            node.then((value: unknown) =>
                evaluateNode(value, scope, evaluation),
            ),
        )
    } else if (isElement(node)) {
        collectElement(node, scope, evaluation, out)
    } else {
        throw invalid(
            typeof node === 'function'
                ? `Functions are not valid children; render ${describe(node)} as an element instead`
                : `Found ${describe(node)} as a child; children are elements, strings or numbers`,
            undefined,
        )
    }
}

function collectElement(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
    out: Collector,
): void {
    const { type } = element
    if (type === Fragment) {
        collect(childrenOf(element), scope, evaluation, out)
        return
    }
    if (isContext(type)) {
        const value: unknown = Reflect.get(element.props, 'value')
        const inner: Scope = { context: type, value, parent: scope }
        collect(childrenOf(element), inner, evaluation, out)
        return
    }
    try {
        const name = hostName(type)
        if (name !== undefined) {
            const item = buildHost(name, element, scope, evaluation)
            if (item instanceof Promise) {
                out.addAsync(
                    withFrameAsync(
                        item.then((built) => [built]),
                        element,
                    ),
                )
            } else {
                out.add(item)
            }
            return
        }
        if (typeof type !== 'function') {
            throw invalid(
                `Element types are components; found ${describe(type)}`,
                sourceOf(element),
            )
        }
        // JSX and jsx() type-checked the props against the component.
        const result: unknown = runInScope(scope, () =>
            Reflect.apply(type, undefined, [element.props]),
        )
        if (!(result instanceof Promise)) {
            // Own collection, so async descendants fail with this frame too.
            const items = evaluateNode(result, scope, evaluation)
            if (items instanceof Promise) {
                out.addAsync(withFrameAsync(items, element))
            } else {
                for (const item of items) out.add(item)
            }
            return
        }
        if (evaluation.sync) {
            void result.catch(ignore)
            throw invalid(
                `renderSync() cannot render the async component <${componentName(type)}>; use render() instead`,
                sourceOf(element),
            )
        }
        out.addAsync(
            withFrameAsync(
                result.then((value: unknown) =>
                    evaluateNode(value, scope, evaluation),
                ),
                element,
            ),
        )
    } catch (error) {
        throw withFrame(error, element)
    }
}

function buildHost(
    name: HostName,
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): Item | Promise<Item> {
    const children = evaluateNode(childrenOf(element), scope, evaluation)
    return children instanceof Promise
        ? children.then((items) => build(name, element, items, evaluation))
        : build(name, element, children, evaluation)
}

function build(
    name: HostName,
    element: PdfElement,
    items: readonly Item[],
    evaluation: Evaluation,
): Item {
    // JSX and jsx() type-checked the props against the component's props.
    const { props } = element
    let item: Item
    switch (name) {
        case 'Document':
            item = {
                kind: 'document',
                value: document(
                    props as DocumentAttributes,
                    pagesOf(items, element),
                ),
                element,
            }
            break
        case 'Page':
            item = {
                kind: 'page',
                value: page(props as PageAttributes, nodesOf(items, element)),
                element,
            }
            break
        case 'View':
            item = {
                kind: 'node',
                value: view(props as ViewAttributes, nodesOf(items, element)),
                element,
            }
            break
        case 'Text':
            item = {
                kind: 'node',
                value: text(props as TextAttributes, textOf(items, element)),
                element,
            }
            break
        case 'Image':
            noChildren(items, element)
            item = {
                kind: 'node',
                value: image(props as ImageAttributes),
                element,
            }
            break
        case 'Svg':
            noChildren(items, element)
            item = {
                kind: 'node',
                value: svg(props as SvgAttributes),
                element,
            }
            break
        case 'Link':
            item = {
                kind: 'node',
                value: link(props as LinkAttributes, nodesOf(items, element)),
                element,
            }
            break
        case 'Anchor':
            noChildren(items, element)
            item = {
                kind: 'node',
                value: anchor(props as AnchorAttributes),
                element,
            }
            break
        case 'PageBreak':
            noChildren(items, element)
            item = { kind: 'node', value: pageBreak(), element }
            break
        case 'Keep':
            item = {
                kind: 'node',
                value: keep(props as KeepAttributes, nodesOf(items, element)),
                element,
            }
            break
        case 'Table':
            if ((props as TableAttributes).data !== undefined) {
                // A data table's rows come from `data`.
                noChildren(items, element)
                item = {
                    kind: 'node',
                    value: table(props as DataTableAttributes<object>),
                    element,
                }
                break
            }
            item = {
                kind: 'node',
                value: table(props as TableAttributes, rowsOf(items, element)),
                element,
            }
            break
        case 'Row':
            item = {
                kind: 'row',
                value: row(props as RowAttributes, cellsOf(items, element)),
                element,
            }
            break
        case 'Cell':
            item = {
                kind: 'cell',
                value: cell(
                    props as CellAttributes,
                    cellContentOf(items, element),
                ),
                element,
            }
            break
        default: {
            const unreachable: never = name
            throw new TypeError(`Unknown built-in component ${unreachable}`)
        }
    }
    if (hasSource(element)) {
        evaluation.elements ??= new WeakMap()
        evaluation.elements.set(item.value, element)
    }
    return item
}

const misplaced = (item: Item, parent: PdfElement): RentnerPdfError => {
    const parentName = componentName(parent.type)
    switch (item.kind) {
        case 'text':
            return invalid(
                `Text must be inside <Text>: found ${quote(item.value)} in <${parentName}>`,
                sourceOf(parent),
            )
        case 'document':
            return invalid(
                `<Document> must be the root element; found it inside <${parentName}>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        case 'page':
            return invalid(
                `<Page> must be a direct child of <Document>; found it inside <${parentName}>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        case 'node':
            return invalid(
                parentName === 'Table' || parentName === 'Row'
                    ? `<${parentName}> children are ${parentName === 'Table' ? '<Row>' : '<Cell>'} elements; found ${describeItem(item)}`
                    : `${describeItem(item)} must be inside a <Page>; found it directly inside <Document>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        case 'row':
            return invalid(
                `<Row> must be a direct child of <Table>; found it inside <${parentName}>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        case 'cell':
            return invalid(
                `<Cell> must be a direct child of <Row>; found it inside <${parentName}>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        default: {
            const unreachable: never = item
            return unreachable
        }
    }
}

const pagesOf = (items: readonly Item[], parent: PdfElement): PageInput[] => {
    const pages: PageInput[] = []
    for (const item of items) {
        if (item.kind === 'page') pages.push(item.value)
        else if (item.kind !== 'text' || !isBlank(item.value)) {
            throw misplaced(item, parent)
        }
    }
    return pages
}

const nodesOf = (items: readonly Item[], parent: PdfElement): NodeInput[] => {
    const nodes: NodeInput[] = []
    for (const item of items) {
        if (item.kind === 'node') nodes.push(item.value)
        else if (item.kind !== 'text' || !isBlank(item.value)) {
            throw misplaced(item, parent)
        }
    }
    return nodes
}

const rowsOf = (
    items: readonly Item[],
    parent: PdfElement,
): ({ t: 'row' } & RowNodeInput)[] => {
    const rows: ({ t: 'row' } & RowNodeInput)[] = []
    for (const item of items) {
        if (item.kind === 'row') rows.push(item.value)
        else if (item.kind !== 'text' || !isBlank(item.value)) {
            throw misplaced(item, parent)
        }
    }
    return rows
}

const cellsOf = (
    items: readonly Item[],
    parent: PdfElement,
): ({ t: 'cell' } & CellNodeInput)[] => {
    const cells: ({ t: 'cell' } & CellNodeInput)[] = []
    for (const item of items) {
        if (item.kind === 'cell') cells.push(item.value)
        else if (item.kind !== 'text' || !isBlank(item.value)) {
            throw misplaced(item, parent)
        }
    }
    return cells
}

/**
 * A cell's content: content nodes, or strings and numbers concatenated into
 * one text node (blank text alone is no content).
 */
const cellContentOf = (
    items: readonly Item[],
    parent: PdfElement,
): NodeInput[] | string => {
    const content = items.filter(
        (item) => item.kind !== 'text' || !isBlank(item.value),
    )
    if (content.length > 0 && content.every((item) => item.kind === 'text')) {
        return items
            .map((item) => (item.kind === 'text' ? item.value : ''))
            .join('')
    }
    return nodesOf(items, parent)
}

/** `Image`, `Svg`, `Anchor` and `PageBreak` render no children; blank text is ignored. */
const noChildren = (items: readonly Item[], parent: PdfElement): void => {
    const child = items.find(
        (item) => item.kind !== 'text' || !isBlank(item.value),
    )
    if (child === undefined) return
    throw invalid(
        `<${componentName(parent.type)}> has no children; found ${describeItem(child)}`,
        (child.kind === 'text' ? undefined : sourceOf(child.element)) ??
            sourceOf(parent),
    )
}

const textOf = (items: readonly Item[], parent: PdfElement): string => {
    let content = ''
    for (const item of items) {
        if (item.kind !== 'text') {
            throw invalid(
                `<Text> children must be strings or numbers; nested elements such as ${describeItem(item)} are not supported yet`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
        content += item.value
    }
    return content
}

const pathSegment = /[^.[\]]+/g

/** Finds the JSX source of the deepest element along an IR path. */
const locate = (
    root: DocumentInput,
    path: string,
    elements: WeakMap<object, PdfElement>,
): SourceLocation | undefined => {
    let current: unknown = root
    let found = elements.get(root)
    for (const [segment] of path.matchAll(pathSegment)) {
        if (typeof current !== 'object' || current === null) break
        current = Reflect.get(current, segment)
        if (typeof current === 'object' && current !== null) {
            found = elements.get(current) ?? found
        }
    }
    return found === undefined ? undefined : sourceOf(found)
}

const finish = (items: readonly Item[], evaluation: Evaluation): Evaluated => {
    const rendered = items.filter(
        (item) => item.kind !== 'text' || !isBlank(item.value),
    )
    const [root] = rendered
    if (rendered.length !== 1 || root?.kind !== 'document') {
        const found =
            rendered.length === 0
                ? 'it rendered nothing'
                : `found ${rendered.slice(0, 3).map(describeItem).join(', ')}`
        const source =
            root === undefined || root.kind === 'text'
                ? undefined
                : sourceOf(root.element)
        throw invalid(
            `The root element must render one <Document>; ${found}`,
            source,
        )
    }
    const { elements } = evaluation
    return elements === undefined
        ? { document: root.value }
        : {
              document: root.value,
              locate: (path) => locate(root.value, path, elements),
          }
}

/** Evaluates an element tree; components may be `async`. */
export async function evaluate(element: PdfElement): Promise<Evaluated> {
    const evaluation: Evaluation = { sync: false, elements: undefined }
    return finish(await evaluateNode(element, null, evaluation), evaluation)
}

/** Evaluates an element tree synchronously; async components are errors. */
export function evaluateSync(element: PdfElement): Evaluated {
    const evaluation: Evaluation = { sync: true, elements: undefined }
    const items = evaluateNode(element, null, evaluation)
    if (items instanceof Promise) {
        void items.catch(ignore)
        throw invalid(
            'renderSync() cannot render async components; use render() instead',
            sourceOf(element),
        )
    }
    return finish(items, evaluation)
}

/**
 * Evaluates a JSX element tree to the IR document the engine renders, for
 * logging, snapshots or caching. Components may be `async`. Image and SVG
 * nodes carry their content in `src`; the engine sends it next to the JSON.
 */
export async function renderToIr(element: PdfElement): Promise<DocumentInput> {
    return (await evaluate(element)).document
}

/** Like {@link renderToIr}, for synchronous component trees. */
export function renderToIrSync(element: PdfElement): DocumentInput {
    return evaluateSync(element).document
}
