// Evaluates lazy JSX elements to the IR. Components run here, inside
// `render()`, so they may be `async` and may read context. Evaluation stays
// synchronous until a component returns a promise; async siblings then run
// concurrently and their results keep document order. An aborted signal
// stops the traversal before the next component runs, and the evaluation
// rejects with `ABORTED` at once instead of waiting for pending components.
import { hostName } from '../components/host.ts'
import { REACT_COMPONENT } from '../components/react-component.ts'
import type { HostName } from '../components/Types/host.ts'
import type {
    AnchorAttributes,
    DataTableAttributes,
    ImageAttributes,
    LinkAttributes,
    MarkerProps,
    PageAttributes,
    PageReferenceProps,
    PageVariantProps,
    SvgAttributes,
    TableAttributes,
    TableCellInput,
    TextAttributes,
    UntypedTableColumn,
} from '../components/Types/props.ts'
import { raceAbort, throwIfAborted } from '../engine/abort.ts'
import { defineComponentStack, RentnerPdfError } from '../engine/errors.ts'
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
    pageReference,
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

const pageFields = {
    PageNumber: pageNumber,
    PageReference: (props) => pageReference(props as PageReferenceProps),
    TotalPages: totalPages,
    Marker: (props) => marker(props as MarkerProps),
} satisfies Record<string, (props: PdfElement['props']) => Placeholder>

const ignore = (): void => undefined
const evaluationCheckpoint = Promise.resolve()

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
        // oxlint-disable-next-line typescript/await-thenable -- synchronous parts keep their place in document order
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

const isBlank = (value: string): boolean => {
    if (value.length === 0) return true
    const first = value.charCodeAt(0)
    if (first > 32 && first < 0x80) return false
    return /^\s*$/.test(value)
}

/** Whether an item is content: anything but blank JSX text. */
const isContent = (item: Item): boolean =>
    item.kind !== 'text' || !isBlank(item.value)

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
    defineComponentStack(error, previous + frame)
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
    (element.props as { children?: unknown }).children

const isList = (value: unknown): value is readonly unknown[] =>
    Array.isArray(value)

const noItems: Item[] = []
const emptyNodes: readonly NodeInput[] = []

const recordSource = (
    element: PdfElement,
    value: object,
    evaluation: Evaluation,
): void => {
    if (hasSource(element)) {
        evaluation.elements ??= new WeakMap()
        evaluation.elements.set(value, element)
    }
}

const hostKindOf = (name: HostName): Item['kind'] => {
    switch (name) {
        case 'Document':
            return 'document'
        case 'Page':
            return 'page'
        case 'Row':
            return 'row'
        case 'Cell':
            return 'cell'
        case 'PageNumber':
        case 'PageReference':
        case 'TotalPages':
        case 'Marker':
            return 'field'
        default:
            return 'node'
    }
}

/**
 * Pure fast path for synchronous built-in host subtrees: builds the IR node
 * directly without intermediate `Collector` / `Item` wrapper arrays. Returns
 * `undefined` if any descendant is a custom component, fragment, context,
 * promise, or invalid child, so the caller can run the full path unchanged
 * without having executed any user component code.
 */
function tryBuildHostSync(
    name: HostName,
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
): Item['value'] | undefined {
    const { props } = element
    const rawChildren = childrenOf(element)
    let value: Item['value']
    switch (name) {
        case 'Text': {
            let content: TextInput | undefined
            if (
                rawChildren === null ||
                rawChildren === undefined ||
                typeof rawChildren === 'boolean'
            ) {
                content = ''
            } else if (typeof rawChildren === 'string') {
                content = rawChildren
            } else if (
                typeof rawChildren === 'number' ||
                typeof rawChildren === 'bigint'
            ) {
                content = String(rawChildren)
            } else if (Array.isArray(rawChildren)) {
                const parts: (string | Placeholder)[] = []
                let allStrings = true
                for (let index = 0; index < rawChildren.length; index += 1) {
                    const part: unknown = rawChildren[index]
                    if (
                        part === null ||
                        part === undefined ||
                        typeof part === 'boolean'
                    ) {
                        continue
                    }
                    if (typeof part === 'string') {
                        parts.push(part)
                    } else if (
                        typeof part === 'number' ||
                        typeof part === 'bigint'
                    ) {
                        parts.push(String(part))
                    } else if (isElement(part)) {
                        const fieldName = hostName(part.type)
                        const partChildren = childrenOf(part)
                        if (
                            fieldName !== undefined &&
                            fieldName in pageFields &&
                            (partChildren === null ||
                                partChildren === undefined ||
                                typeof partChildren === 'boolean')
                        ) {
                            allStrings = false
                            const built = pageFields[
                                fieldName as keyof typeof pageFields
                            ](part.props)
                            recordSource(part, built, evaluation)
                            parts.push(built)
                        } else {
                            return undefined
                        }
                    } else {
                        return undefined
                    }
                }
                content = allStrings ? (parts as string[]).join('') : parts
            } else {
                return undefined
            }
            value = text(props as TextAttributes, content)
            break
        }
        case 'Cell': {
            let content: string | readonly NodeInput[]
            if (
                rawChildren === null ||
                rawChildren === undefined ||
                typeof rawChildren === 'boolean'
            ) {
                content = emptyNodes
            } else if (typeof rawChildren === 'string') {
                content = isBlank(rawChildren) ? emptyNodes : rawChildren
            } else if (
                typeof rawChildren === 'number' ||
                typeof rawChildren === 'bigint'
            ) {
                content = String(rawChildren)
            } else {
                const nodes: NodeInput[] = []
                if (
                    !tryCollectSync(
                        rawChildren,
                        'node',
                        scope,
                        evaluation,
                        nodes,
                    )
                ) {
                    return undefined
                }
                content = nodes
            }
            value = cell(props, content)
            break
        }
        case 'Row': {
            const cells: ChildValue['cell'][] = []
            if (
                !tryCollectSync(rawChildren, 'cell', scope, evaluation, cells)
            ) {
                return undefined
            }
            value = row(props, cells)
            break
        }
        case 'View': {
            const nodes: NodeInput[] = []
            if (
                !tryCollectSync(rawChildren, 'node', scope, evaluation, nodes)
            ) {
                return undefined
            }
            value = view(props, nodes)
            break
        }
        case 'Link': {
            const nodes: NodeInput[] = []
            if (
                !tryCollectSync(rawChildren, 'node', scope, evaluation, nodes)
            ) {
                return undefined
            }
            value = link(props as LinkAttributes, nodes)
            break
        }
        case 'Keep': {
            const nodes: NodeInput[] = []
            if (
                !tryCollectSync(rawChildren, 'node', scope, evaluation, nodes)
            ) {
                return undefined
            }
            value = keep(props, nodes)
            break
        }
        case 'Table': {
            if ((props as TableAttributes).data !== undefined) {
                return undefined
            }
            const rows: ChildValue['row'][] = []
            if (!tryCollectSync(rawChildren, 'row', scope, evaluation, rows)) {
                return undefined
            }
            value = table(props as TableAttributes, rows)
            break
        }
        case 'Image':
        case 'Svg':
        case 'Anchor':
        case 'PageBreak': {
            if (
                rawChildren !== null &&
                rawChildren !== undefined &&
                typeof rawChildren !== 'boolean'
            ) {
                return undefined
            }
            value =
                name === 'Image'
                    ? image(props as ImageAttributes)
                    : name === 'Svg'
                      ? svg(props as SvgAttributes)
                      : name === 'Anchor'
                        ? anchor(props as AnchorAttributes)
                        : pageBreak()
            break
        }
        case 'Page': {
            const record = props as Record<string, unknown>
            if (pageVariantNames.some((key) => record[key] !== undefined)) {
                return undefined
            }
            const tryRegion = (
                region: unknown,
            ): NodeInput | undefined | false => {
                if (region === undefined || region === null) return undefined
                if (!isElement(region)) return false
                const regionName = hostName(region.type)
                if (
                    regionName === undefined ||
                    hostKindOf(regionName) !== 'node'
                ) {
                    return false
                }
                const built = tryBuildHostSync(
                    regionName,
                    region,
                    scope,
                    evaluation,
                )
                return built === undefined ? false : (built as NodeInput)
            }
            const header = tryRegion(record.header)
            if (header === false) return undefined
            const footer = tryRegion(record.footer)
            if (footer === false) return undefined
            const nodes: NodeInput[] = []
            if (
                !tryCollectSync(rawChildren, 'node', scope, evaluation, nodes)
            ) {
                return undefined
            }
            const attributes =
                header === undefined && footer === undefined
                    ? props
                    : { ...props, header, footer }
            value = page(attributes, nodes)
            break
        }
        case 'Document': {
            const pages: ChildValue['page'][] = []
            if (
                !tryCollectSync(rawChildren, 'page', scope, evaluation, pages)
            ) {
                return undefined
            }
            value = document(props, pages)
            break
        }
        default:
            return undefined
    }
    recordSource(element, value, evaluation)
    return value
}

function tryCollectSync<Kind extends ChildKind>(
    node: unknown,
    expected: Kind,
    scope: Scope | null,
    evaluation: Evaluation,
    out: ChildValue[Kind][],
): boolean {
    if (node === null || node === undefined || typeof node === 'boolean') {
        return true
    }
    if (typeof node === 'string') {
        return isBlank(node)
    }
    if (Array.isArray(node)) {
        for (let index = 0; index < node.length; index += 1) {
            if (
                !tryCollectSync(node[index], expected, scope, evaluation, out)
            ) {
                return false
            }
        }
        return true
    }
    if (!isElement(node)) return false
    const name = hostName(node.type)
    if (name === undefined || hostKindOf(name) !== expected) return false
    const built = tryBuildHostSync(name, node, scope, evaluation)
    if (built === undefined) return false
    out.push(built as ChildValue[Kind])
    return true
}

const singleItem = (item: Item, out?: Collector): Item[] => {
    if (out === undefined) return [item]
    out.add(item)
    return noItems
}

function evaluateNode(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
): Items {
    if (!isList(node)) return evaluateSingle(node, scope, evaluation)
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
    if (isList(node)) {
        for (const child of node) collect(child, scope, evaluation, out)
        return
    }
    const items = evaluateSingle(node, scope, evaluation, out)
    if (items instanceof Promise) out.addAsync(items)
    else for (const item of items) out.add(item)
}

function evaluateSingle(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    out?: Collector,
): Items {
    if (node === null || node === undefined || typeof node === 'boolean') {
        return noItems
    }
    if (typeof node === 'string')
        return singleItem({ kind: 'text', value: node }, out)
    if (typeof node === 'number' || typeof node === 'bigint') {
        return singleItem({ kind: 'text', value: String(node) }, out)
    }
    if (node instanceof Promise) {
        if (evaluation.sync) {
            void node.catch(ignore)
            throw invalid(
                'renderSync() cannot wait for a promise child; use render() instead',
                undefined,
            )
        }
        return node.then((value: unknown) =>
            evaluateNode(value, scope, evaluation),
        )
    }
    if (isElement(node)) return evaluateElement(node, scope, evaluation, out)
    throw invalid(
        typeof node === 'function'
            ? `Functions are not valid children; render ${describe(node)} as an element instead`
            : `Found ${describe(node)} as a child; children are elements, strings or numbers`,
        undefined,
    )
}

function evaluateElement(
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
    out?: Collector,
): Items {
    const { type } = element
    const context = type !== Fragment && isContext(type) ? type : undefined
    if (type === Fragment || context !== undefined) {
        const inner =
            context === undefined
                ? scope
                : {
                      context,
                      value: (element.props as { value?: unknown }).value,
                      parent: scope,
                  }
        const children = childrenOf(element)
        if (out === undefined) return evaluateNode(children, inner, evaluation)
        collect(children, inner, evaluation, out)
        return noItems
    }
    try {
        const name = hostName(type)
        if (name !== undefined) {
            const item = buildHost(name, element, scope, evaluation)
            return item instanceof Promise
                ? withFrameAsync(
                      item.then((built) => [built]),
                      element,
                  )
                : singleItem(item, out)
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
            type(element.props as never),
        )
        if (result instanceof Promise) {
            if (evaluation.sync) {
                void result.catch(ignore)
                throw invalid(
                    `renderSync() cannot render the async component <${componentName(type)}>; use render() instead`,
                    sourceOf(element),
                )
            }
            return withFrameAsync(
                result.then((value: unknown) =>
                    evaluateNode(value, scope, evaluation),
                ),
                element,
            )
        }
        const items = evaluateNode(result, scope, evaluation)
        return items instanceof Promise ? withFrameAsync(items, element) : items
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
    const fast = tryBuildHostSync(name, element, scope, evaluation)
    if (fast !== undefined) {
        return { kind: hostKindOf(name), value: fast, element } as Item
    }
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
    const { data, columns } = element.props as {
        data?: unknown
        columns?: unknown
    }
    // Without arrays, the encoder reports `data` and `columns`.
    if (!isList(data) || !isList(columns)) return undefined
    const result = new Map<number, Item[][]>()
    const pending: Promise<unknown>[] = []
    try {
        for (const [column, input] of columns.entries()) {
            const render: unknown =
                typeof input === 'object' && input !== null
                    ? (input as { cell?: unknown }).cell
                    : undefined
            if (typeof render !== 'function') continue
            const rows: Item[][] = []
            result.set(column, rows)
            for (const [index, item] of data.entries()) {
                // Renderers are user code like components: none runs after an abort.
                throwIfAborted(evaluation.signal)
                const value: unknown = runInScope(scope, () =>
                    (render as (row: unknown, rowIndex: number) => unknown)(
                        item,
                        index,
                    ),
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
    const content = items.filter(isContent)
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
    const props = element.props as Record<string, unknown>
    const { header, footer } = props
    if (header !== undefined && header !== null) {
        evaluateProp(header, (items) => (result.header = items))
    }
    if (footer !== undefined && footer !== null) {
        evaluateProp(footer, (items) => (result.footer = items))
    }
    for (const key of pageVariantNames) {
        const variant: unknown = props[key]
        if (typeof variant !== 'object' || variant === null) continue
        const evaluated: { header?: Item[] | null; footer?: Item[] | null } = {}
        result.variants[key] = evaluated
        for (const slot of ['header', 'footer'] as const) {
            const value: unknown = (
                variant as { header?: unknown; footer?: unknown }
            )[slot]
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
    attributes.header =
        regions.header === undefined
            ? undefined
            : regionNode(regions.header, parent)
    attributes.footer =
        regions.footer === undefined
            ? undefined
            : regionNode(regions.footer, parent)
    for (const key of pageVariantNames) {
        const evaluated = regions.variants[key]
        if (evaluated === undefined) {
            attributes[key] = undefined
            continue
        }
        const source = (props as Record<string, unknown>)[
            key
        ] as PageVariantProps<unknown>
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
    return attributes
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
                value: document(props, collectChildren('page', items, element)),
                element,
            }
            break
        case 'Page':
            item = {
                kind: 'page',
                value: page(
                    pageRegions(props, regions, element),
                    collectChildren('node', items, element),
                ),
                element,
            }
            break
        case 'View':
            item = {
                kind: 'node',
                value: view(props, collectChildren('node', items, element)),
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
                value: keep(props, collectChildren('node', items, element)),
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
                value: row(props, collectChildren('cell', items, element)),
                element,
            }
            break
        case 'Cell':
            item = {
                kind: 'cell',
                value: cell(props, cellContentOf(items, element)),
                element,
            }
            break
        case 'PageNumber':
        case 'PageReference':
        case 'TotalPages':
        case 'Marker':
            noChildren(items, element)
            item = {
                kind: 'field',
                value: pageFields[name](props),
                element,
            }
            break
        default: {
            const unreachable: never = name
            throw new TypeError(
                `Unknown built-in component ${String(unreachable)}`,
            )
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
    if (item.kind === 'text') {
        return invalid(
            `Text must be inside <Text>: found ${quote(item.value)} in <${parentName}>`,
            sourceOf(parent),
        )
    }
    const source = sourceOf(item.element) ?? sourceOf(parent)
    switch (item.kind) {
        case 'document':
            return invalid(
                `<Document> must be the root element; found it inside <${parentName}>`,
                source,
            )
        case 'page':
            return invalid(
                `<Page> must be a direct child of <Document>; found it inside <${parentName}>`,
                source,
            )
        case 'node':
            return invalid(
                parentName === 'Table' || parentName === 'Row'
                    ? `<${parentName}> children are ${parentName === 'Table' ? '<Row>' : '<Cell>'} elements; found ${describeItem(item)}`
                    : `${describeItem(item)} must be inside a <Page>; found it directly inside <Document>`,
                source,
            )
        case 'row':
            return invalid(
                `<Row> must be a direct child of <Table>; found it inside <${parentName}>`,
                source,
            )
        case 'cell':
            return invalid(
                `<Cell> must be a direct child of <Row>; found it inside <${parentName}>`,
                source,
            )
        case 'field':
            return invalid(
                `${describeItem(item)} must be inside <Text>; found it in <${parentName}>`,
                source,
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
        else if (isContent(item)) {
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
    const content = items.filter(isContent)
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
    const child = items.find(isContent)
    if (child === undefined) return
    throw invalid(
        `<${componentName(parent.type)}> has no children; found ${describeItem(child)}`,
        (child.kind === 'text' ? undefined : sourceOf(child.element)) ??
            sourceOf(parent),
    )
}

const textOf = (items: readonly Item[], parent: PdfElement): TextInput => {
    if (items.length === 0) return ''
    if (items.length === 1) {
        const first = items[0] as Item
        if (first.kind === 'text') return first.value
    }
    const parts: (string | Placeholder)[] = []
    let allStrings = true
    for (let index = 0; index < items.length; index += 1) {
        const item = items[index] as Item
        if (item.kind === 'field') {
            allStrings = false
            parts.push(item.value)
            continue
        }
        if (item.kind !== 'text') {
            throw invalid(
                `<Text> accepts strings, numbers and placeholders. Found ${describeItem(item)}.`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
        parts.push(item.value)
    }
    return allStrings ? (parts as string[]).join('') : parts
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
        current = (current as Record<string, unknown>)[segment]
        if (typeof current === 'object' && current !== null) {
            found = elements.get(current) ?? found
        }
    }
    return found === undefined ? undefined : sourceOf(found)
}

const finish = (items: readonly Item[], evaluation: Evaluation): Evaluated => {
    const rendered = items.filter(isContent)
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
    throwIfAborted(signal)
    const evaluation: Evaluation = { sync: false, elements: undefined, signal }
    let items = evaluateNode(element, null, evaluation)
    if (items instanceof Promise) items = await raceAbort(items, signal)
    else if (signal !== undefined) {
        // The caller can still abort immediately after starting a synchronous tree.
        await evaluationCheckpoint
        throwIfAborted(signal)
    }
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
