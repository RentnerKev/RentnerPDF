// Evaluates lazy JSX elements to the IR. Components run here, inside
// `render()`, so they may be `async` and may read context. Evaluation stays
// synchronous until a component returns a promise; async siblings then run
// concurrently and their results keep document order. An aborted signal
// stops the traversal before the next component runs, and the evaluation
// rejects with `ABORTED` at once instead of waiting for pending components.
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
    MarkerProps,
    PageAttributes,
    PageNumberProps,
    PageVariantProps,
    SvgAttributes,
    RowAttributes,
    TableAttributes,
    TableCellInput,
    TextAttributes,
    UntypedTableColumn,
    TotalPagesProps,
    ViewAttributes,
} from '../components/Types/props.ts'
import { raceAbort, throwIfAborted } from '../engine/abort.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type { RenderOptions } from '../engine/Types/render-options.ts'
import {
    anchor,
    cell,
    document,
    image,
    keep,
    link,
    marker,
    page,
    pageBreak,
    pageNumber,
    svg,
    row,
    table,
    text,
    type TextInput,
    totalPages,
    view,
} from '../ir/factories.ts'
import type { Placeholder } from '../ir/ir.generated.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type { DocumentInput, NodeInput } from '../ir/Types/input.ts'
import { isContext, runInScope } from './context.ts'
import { Fragment, isElement } from './element.ts'
import { formatSource, hasSource, sourceOf } from './source.ts'
import type { Scope } from './Types/context.ts'
import type { PdfElement, SourceLocation } from './Types/element.ts'
import type {
    CustomCellItems,
    Evaluated,
    Evaluation,
    Item,
    RegionItems,
} from './Types/evaluate.ts'

type Items = Item[] | Promise<Item[]>

const ignore = (): void => undefined

/** Marks the components of `@rentnerkev/pdf/react` (`react/components.ts`). */
const REACT_COMPONENT = Symbol.for('rentnerpdf.react-component')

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

/** Whether `error` is the `ABORTED` error of a cancelled evaluation. */
const isAborted = (error: unknown): boolean =>
    error instanceof RentnerPdfError && error.code === 'ABORTED'

/**
 * Appends the element to the error's component stack, innermost first.
 * `ABORTED` errors stay unchanged: they can be the caller's abort reason.
 */
const withFrame = (error: unknown, element: PdfElement): unknown => {
    if (typeof error !== 'object' || error === null || isAborted(error)) {
        return error
    }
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
        if (REACT_COMPONENT in type) {
            throw invalid(
                `<${componentName(type)}> from @rentnerkev/pdf/react renders only with renderToPdf(); with the own JSX runtime, import the components from @rentnerkev/pdf`,
                sourceOf(element),
            )
        }
        // Traversal stops before the next component runs.
        throwIfAborted(evaluation.signal)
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
    let regions: RegionItems | Promise<RegionItems> | undefined
    let cells: CustomCellItems | Promise<CustomCellItems> | undefined
    try {
        if (name === 'Page') {
            regions = evaluateRegions(element, scope, evaluation)
        } else if (name === 'Table') {
            cells = evaluateCustomCells(element, scope, evaluation)
        }
    } catch (error) {
        // Pending children must not reject unobserved.
        if (children instanceof Promise) void children.catch(ignore)
        throw error
    }
    if (
        children instanceof Promise ||
        regions instanceof Promise ||
        cells instanceof Promise
    ) {
        return Promise.all([children, regions, cells]).then(
            ([items, evaluatedRegions, evaluatedCells]) =>
                build(
                    name,
                    element,
                    items,
                    evaluation,
                    evaluatedRegions,
                    evaluatedCells,
                ),
        )
    }
    return build(name, element, children, evaluation, regions, cells)
}

/**
 * Calls the `cell` of a data table's columns for every row and evaluates
 * what it returns like children; `undefined` without such columns.
 */
function evaluateCustomCells(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): CustomCellItems | Promise<CustomCellItems> | undefined {
    const data: unknown = Reflect.get(element.props, 'data')
    const columns: unknown = Reflect.get(element.props, 'columns')
    // Without arrays, the encoder reports `data` and `columns`.
    if (!isList(data) || !isList(columns)) return undefined
    const result = new Map<number, Item[][]>()
    const pending: Promise<unknown>[] = []
    try {
        for (const [column, input] of columns.entries()) {
            const render: unknown =
                typeof input === 'object' && input !== null
                    ? Reflect.get(input, 'cell')
                    : undefined
            if (typeof render !== 'function') continue
            const rows: Item[][] = []
            result.set(column, rows)
            for (const [index, item] of data.entries()) {
                // Renderers are user code like components: none runs after an abort.
                throwIfAborted(evaluation.signal)
                const value: unknown = runInScope(scope, () =>
                    Reflect.apply(render, undefined, [item, index]),
                )
                const items = evaluateNode(value, scope, evaluation)
                if (items instanceof Promise) {
                    pending.push(
                        items.then((settled) => (rows[index] = settled)),
                    )
                } else {
                    rows[index] = items
                }
            }
        }
    } catch (error) {
        // Cells evaluated before must not reject unobserved.
        for (const part of pending) void part.catch(ignore)
        throw error
    }
    if (result.size === 0) return undefined
    return pending.length === 0
        ? result
        : Promise.all(pending).then(() => result)
}

/** A custom cell from its evaluated items: one `Cell`, or none. */
const customCellOf = (
    items: readonly Item[],
    column: number,
    parent: PdfElement,
): TableCellInput => {
    const content = items.filter(
        (item) => item.kind !== 'text' || !isBlank(item.value),
    )
    const [first] = content
    if (first === undefined) return undefined
    if (content.length === 1 && first.kind === 'cell') return first.value
    throw invalid(
        `The \`cell\` of a data table column returns one <Cell>; column ${column} returned ${content.slice(0, 3).map(describeItem).join(', ')}`,
        (first.kind === 'text' ? undefined : sourceOf(first.element)) ??
            sourceOf(parent),
    )
}

/** A data table's attributes with every `cell` giving its evaluated cell. */
const withCustomCells = (
    attributes: DataTableAttributes<object, unknown>,
    cells: CustomCellItems | undefined,
    parent: PdfElement,
): DataTableAttributes<object> => {
    if (cells === undefined) return attributes as DataTableAttributes<object>
    const input = attributes.columns as readonly UntypedTableColumn<unknown>[]
    const columns: UntypedTableColumn[] = []
    for (const [column, entry] of input.entries()) {
        const rows = cells.get(column)
        if (rows === undefined) {
            columns.push(entry as UntypedTableColumn)
            continue
        }
        const built = rows.map((items) => customCellOf(items, column, parent))
        columns.push({ ...entry, cell: (_item, index) => built[index] })
    }
    return { ...attributes, columns } as unknown as DataTableAttributes<object>
}

/**
 * Evaluates a page's `header` and `footer` props and those of its
 * variants, which are elements like children.
 */
function evaluateRegions(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): RegionItems | Promise<RegionItems> {
    const pending: Promise<void>[] = []
    const evaluateProp = (
        value: unknown,
        store: (items: Item[]) => void,
    ): void => {
        let items: Items
        try {
            items = evaluateNode(value, scope, evaluation)
        } catch (error) {
            // Regions evaluated before must not reject unobserved.
            for (const part of pending) void part.catch(ignore)
            throw error
        }
        if (items instanceof Promise) pending.push(items.then(store))
        else store(items)
    }
    const result: {
        header?: Item[]
        footer?: Item[]
        variants: Record<
            string,
            { header?: Item[] | null; footer?: Item[] | null }
        >
    } = { variants: {} }
    const header: unknown = Reflect.get(element.props, 'header')
    const footer: unknown = Reflect.get(element.props, 'footer')
    if (header !== undefined && header !== null) {
        evaluateProp(header, (items) => (result.header = items))
    }
    if (footer !== undefined && footer !== null) {
        evaluateProp(footer, (items) => (result.footer = items))
    }
    for (const key of pageVariantNames) {
        const variant: unknown = Reflect.get(element.props, key)
        if (typeof variant !== 'object' || variant === null) continue
        const evaluated: { header?: Item[] | null; footer?: Item[] | null } = {}
        result.variants[key] = evaluated
        for (const slot of ['header', 'footer'] as const) {
            const value: unknown = Reflect.get(variant, slot)
            if (value === null) evaluated[slot] = null
            else if (value !== undefined) {
                evaluateProp(value, (items) => (evaluated[slot] = items))
            }
        }
    }
    return pending.length === 0
        ? result
        : Promise.all(pending).then(() => result)
}

/**
 * A header or footer node from evaluated items: one node as it is, several
 * in a view; `undefined` without nodes.
 */
const regionNode = (
    items: readonly Item[],
    parent: PdfElement,
): NodeInput | undefined => {
    const nodes = collectChildren('node', items, parent)
    if (nodes.length <= 1) return nodes[0]
    return view({}, nodes)
}

/** The page's header, footer and variants from their evaluated items. */
const pageRegions = (
    props: PageAttributes,
    regions: RegionItems | undefined,
    parent: PdfElement,
): Parameters<typeof page>[0] => {
    if (regions === undefined) return props
    const attributes: Record<string, unknown> = { ...props }
    for (const key of ['header', 'footer', ...pageVariantNames]) {
        Reflect.deleteProperty(attributes, key)
    }
    if (regions.header !== undefined) {
        attributes.header = regionNode(regions.header, parent)
    }
    if (regions.footer !== undefined) {
        attributes.footer = regionNode(regions.footer, parent)
    }
    for (const key of pageVariantNames) {
        const evaluated = regions.variants[key]
        if (evaluated === undefined) continue
        const source = Reflect.get(props, key) as PageVariantProps<unknown>
        const variant: {
            header?: NodeInput | null
            footer?: NodeInput | null
            letterhead?: PageVariantProps<NodeInput>['letterhead']
        } = {}
        for (const slot of ['header', 'footer'] as const) {
            const items = evaluated[slot]
            if (items === undefined) continue
            // A variant's empty header or footer removes the template's one.
            variant[slot] =
                items === null ? null : (regionNode(items, parent) ?? null)
        }
        if (source.letterhead !== undefined) {
            variant.letterhead = source.letterhead
        }
        attributes[key] = variant
    }
    return attributes as Parameters<typeof page>[0]
}

function build(
    name: HostName,
    element: PdfElement,
    items: readonly Item[],
    evaluation: Evaluation,
    regions?: RegionItems,
    cells?: CustomCellItems,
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
                    collectChildren('page', items, element),
                ),
                element,
            }
            break
        case 'Page':
            item = {
                kind: 'page',
                value: page(
                    pageRegions(props as PageAttributes, regions, element),
                    collectChildren('node', items, element),
                ),
                element,
            }
            break
        case 'View':
            item = {
                kind: 'node',
                value: view(
                    props as ViewAttributes,
                    collectChildren('node', items, element),
                ),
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
                value: link(
                    props as LinkAttributes,
                    collectChildren('node', items, element),
                ),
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
                value: keep(
                    props as KeepAttributes,
                    collectChildren('node', items, element),
                ),
                element,
            }
            break
        case 'Table':
            if ((props as TableAttributes).data !== undefined) {
                // Element rows mix into the rows from `data`.
                item = {
                    kind: 'node',
                    value: table(
                        withCustomCells(
                            props as DataTableAttributes<object, unknown>,
                            cells,
                            element,
                        ),
                        collectChildren('row', items, element),
                    ),
                    element,
                }
                break
            }
            item = {
                kind: 'node',
                value: table(
                    props as TableAttributes,
                    collectChildren('row', items, element),
                ),
                element,
            }
            break
        case 'Row':
            item = {
                kind: 'row',
                value: row(
                    props as RowAttributes,
                    collectChildren('cell', items, element),
                ),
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
        case 'PageNumber':
            noChildren(items, element)
            item = {
                kind: 'field',
                value: pageNumber(props as PageNumberProps),
                element,
            }
            break
        case 'TotalPages':
            noChildren(items, element)
            item = {
                kind: 'field',
                value: totalPages(props as TotalPagesProps),
                element,
            }
            break
        case 'Marker':
            noChildren(items, element)
            item = {
                kind: 'field',
                value: marker(props as MarkerProps),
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
        case 'field':
            return invalid(
                `${describeItem(item)} must be inside <Text>; found it in <${parentName}>`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        default: {
            const unreachable: never = item
            return unreachable
        }
    }
}

type ChildKind = 'page' | 'node' | 'row' | 'cell'
type ChildValue = {
    [Child in Item as Child['kind']]: Child['value']
}

/** Collects children of one kind and ignores blank JSX text between them. */
function collectChildren<Kind extends ChildKind>(
    kind: Kind,
    items: readonly Item[],
    parent: PdfElement,
): ChildValue[Kind][] {
    const children: ChildValue[Kind][] = []
    for (const item of items) {
        if (item.kind === kind) children.push(item.value as ChildValue[Kind])
        else if (item.kind !== 'text' || !isBlank(item.value)) {
            throw misplaced(item, parent)
        }
    }
    return children
}

/**
 * A cell's content: content nodes, or strings, numbers and placeholders
 * joined into one text node (blank text alone is no content).
 */
const cellContentOf = (
    items: readonly Item[],
    parent: PdfElement,
): NodeInput[] | TextInput => {
    const content = items.filter(
        (item) => item.kind !== 'text' || !isBlank(item.value),
    )
    if (
        content.length > 0 &&
        content.every((item) => item.kind === 'text' || item.kind === 'field')
    ) {
        return textOf(items, parent)
    }
    return collectChildren('node', items, parent)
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

const textOf = (items: readonly Item[], parent: PdfElement): TextInput => {
    const parts: (string | Placeholder)[] = []
    for (const item of items) {
        if (item.kind === 'field') {
            parts.push(item.value)
            continue
        }
        if (item.kind !== 'text') {
            throw invalid(
                `<Text> children must be strings, numbers and the placeholders <PageNumber>, <TotalPages> and <Marker>; nested elements such as ${describeItem(item)} are not supported yet`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
        parts.push(item.value)
    }
    return parts.every((part) => typeof part === 'string')
        ? parts.join('')
        : parts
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

/**
 * Evaluates an element tree; components may be `async`. When `signal`
 * aborts, no further component runs and the promise rejects with `ABORTED`
 * at once; components already running are not interrupted, and what they
 * return is discarded.
 */
export async function evaluate(
    element: PdfElement,
    signal?: AbortSignal,
): Promise<Evaluated> {
    const evaluation: Evaluation = { sync: false, elements: undefined, signal }
    // An aborted signal stops the first component; `raceAbort` rejects
    // trees without one and those still waiting for async components.
    const items = await raceAbort(
        Promise.resolve(evaluateNode(element, null, evaluation)),
        signal,
    )
    return finish(items, evaluation)
}

/** Evaluates an element tree synchronously; async components are errors. */
export function evaluateSync(element: PdfElement): Evaluated {
    const evaluation: Evaluation = {
        sync: true,
        elements: undefined,
        signal: undefined,
    }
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
 * `signal` stops the evaluation like a render's: no further component runs
 * and the promise rejects with `ABORTED`.
 */
export async function renderToIr(
    element: PdfElement,
    options?: RenderOptions,
): Promise<DocumentInput> {
    return (await evaluate(element, options?.signal)).document
}

/** Like {@link renderToIr}, for synchronous component trees. */
export function renderToIrSync(element: PdfElement): DocumentInput {
    return evaluateSync(element).document
}
