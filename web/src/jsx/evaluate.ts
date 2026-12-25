// Evaluates lazy JSX elements to the IR. Components run here, inside
// `render()`, so they may be `async` and may read context. Evaluation stays
// synchronous until a component returns a promise; async siblings then run
// concurrently and their results keep document order. An aborted signal
// stops the traversal before the next component runs, and the evaluation
// rejects with `ABORTED` at once instead of waiting for pending components.
import { hostName } from '../components/host.ts'
import { inlineTextFields, linkDestination } from '../components/inline-text.ts'
import { InvoiceCheckContext } from '../components/invoice-check-context.ts'
import { REACT_COMPONENT } from '../components/react-component.ts'
import type { HostName } from '../components/Types/host.types.ts'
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
} from '../components/Types/props.types.ts'
import { raceAbort, throwIfAborted } from '../engine/abort.ts'
import { defineComponentStack, RentnerPdfError } from '../engine/errors.ts'
import type { RenderOptions } from '../engine/Types/render-options.types.ts'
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
    textContent,
    type TextInput,
    totalPages,
    view,
} from '../ir/factories.ts'
import type { InvoiceXmlCheck } from '../invoice/Types/generated-xml.types.ts'
import type { Placeholder, TextPart } from '../ir/ir.generated.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type { DocumentInput, NodeInput } from '../ir/Types/input.types.ts'
import { isContext, runInScope } from './context.ts'
import { Fragment, isElement } from './element.ts'
import { formatSource, hasSource, sourceOf } from './source.ts'
import type { Scope } from './Types/context.types.ts'
import type { PdfElement, SourceLocation } from './Types/element.types.ts'
import type {
    CustomCellItems,
    Evaluated,
    Evaluation,
    Item,
    RegionItems,
} from './Types/evaluate.types.ts'

type Items = Item[] | Promise<Item[]>

const pageFields = {
    PageNumber: pageNumber,
    PageReference: (props) => pageReference(props as PageReferenceProps),
    TotalPages: totalPages,
    Marker: (props) => marker(props as MarkerProps),
} satisfies Record<string, (props: PdfElement['props']) => Placeholder>

function ignore(): void {
    return undefined
}
const evaluationCheckpoint = Promise.resolve()

function abandon(parts: readonly Items[] | undefined): void {
    for (const part of parts ?? []) {
        if (part instanceof Promise) void part.catch(ignore)
    }
}

function settleParts(parts: Items[], tail: Item[]): Promise<Item[]> {
    parts.push(tail)
    // eslint-disable-next-line @typescript-eslint/await-thenable -- synchronous parts keep their place in document order
    return Promise.all(parts).then((settled) => settled.flat())
}

function componentName(type: unknown): string {
    const name = hostName(type)
    if (name !== undefined) return name
    if (typeof type !== 'function') return 'Anonymous'
    if ('displayName' in type && typeof type.displayName === 'string') {
        return type.displayName
    }
    return type.name === '' ? 'Anonymous' : type.name
}

function quote(value: string): string {
    return JSON.stringify(
        value.length > 40 ? `${value.slice(0, 37)}...` : value,
    )
}

function describe(value: unknown): string {
    if (isElement(value)) return `<${componentName(value.type)}>`
    if (typeof value === 'function') return `function ${componentName(value)}`
    if (typeof value === 'object' && value !== null) {
        return `an object with keys {${Object.keys(value).join(', ')}}`
    }
    return String(value)
}

function describeItem(item: Item): string {
    return item.kind === 'text'
        ? `text ${quote(item.value)}`
        : `<${componentName(item.element.type)}>`
}

function isBlank(value: string): boolean {
    if (value.length === 0) return true
    const first = value.charCodeAt(0)
    return !(first > 32 && first < 128) && /^\s*$/.test(value)
}

/** Whether an item is content: anything but blank JSX text. */
function isContent(item: Item): boolean {
    return item.kind !== 'text' || !isBlank(item.value)
}

function invalid(
    message: string,
    source: SourceLocation | undefined,
): RentnerPdfError {
    return new RentnerPdfError(
        'INVALID_DOCUMENT',
        message,
        undefined,
        source === undefined ? undefined : { source },
    )
}

/** Whether `error` is the `ABORTED` error of a cancelled evaluation. */
function isAborted(error: unknown): boolean {
    return error instanceof RentnerPdfError && error.code === 'ABORTED'
}

/**
 * Appends the element to the error's component stack, innermost first.
 * `ABORTED` errors stay unchanged: they can be the caller's abort reason.
 */
function withFrame(error: unknown, element: PdfElement): unknown {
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

function withFrameAsync<T>(
    promise: Promise<T>,
    element: PdfElement,
): Promise<T> {
    return promise.catch((error: unknown) => {
        throw withFrame(error, element)
    })
}

function childrenOf(element: PdfElement): unknown {
    return (element.props as { children?: unknown }).children
}

function isList(value: unknown): value is readonly unknown[] {
    return Array.isArray(value)
}

const noItems: Item[] = []
const emptyNodes: readonly NodeInput[] = []

function isEmpty(value: unknown): boolean {
    return value === null || value === undefined || typeof value === 'boolean'
}

function recordSource(
    element: PdfElement,
    value: object,
    evaluation: Evaluation,
): void {
    if (hasSource(element)) {
        evaluation.elements ??= new WeakMap()
        evaluation.elements.set(value, element)
    }
}

function singleItem(item: Item, out?: Item[]): Item[] {
    if (out === undefined) return [item]
    out.push(item)
    return noItems
}

function evaluateNode(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText = false,
): Items {
    if (!isList(node)) return evaluateSingle(node, scope, evaluation, inText)
    const items: Item[] = []
    const parts = collect(node, scope, evaluation, inText, items)
    return parts === undefined ? items : settleParts(parts, items)
}

function collect(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
    out: Item[],
    parts?: Items[],
): Items[] | undefined {
    if (isList(node)) {
        try {
            for (const child of node) {
                parts = collect(child, scope, evaluation, inText, out, parts)
            }
            return parts
        } catch (error) {
            abandon(parts)
            throw error
        }
    }
    const items = evaluateSingle(node, scope, evaluation, inText, out)
    if (items instanceof Promise) {
        parts ??= []
        parts.push(out.splice(0), items)
    } else {
        for (const item of items) out.push(item)
    }
    return parts
}

function evaluateSingle(
    node: unknown,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
    out?: Item[],
): Items {
    if (isEmpty(node)) return noItems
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
            evaluateNode(value, scope, evaluation, inText),
        )
    }
    if (isElement(node))
        return evaluateElement(node, scope, evaluation, inText, out)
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
    inText: boolean,
    out?: Item[],
): Items {
    const { type } = element
    const name = hostName(type)
    if (name === undefined) {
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
            if (out === undefined)
                return evaluateNode(children, inner, evaluation, inText)
            const parts = collect(children, inner, evaluation, inText, out)
            return parts === undefined
                ? noItems
                : settleParts(parts, out.splice(0))
        }
    }
    try {
        if (name !== undefined) {
            const item = buildHost(name, element, scope, evaluation, inText)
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
                    evaluateNode(value, scope, evaluation, inText),
                ),
                element,
            )
        }
        const items = evaluateNode(result, scope, evaluation, inText)
        return items instanceof Promise ? withFrameAsync(items, element) : items
    } catch (error) {
        throw withFrame(error, element)
    }
}

function leafText(value: unknown): string | undefined {
    return isEmpty(value)
        ? ''
        : typeof value === 'string'
          ? value
          : typeof value === 'number' || typeof value === 'bigint'
            ? String(value)
            : undefined
}

function buildHost(
    name: HostName,
    element: PdfElement,
    scope: Scope | null,
    evaluation: Evaluation,
    inText: boolean,
): Item | Promise<Item> {
    const raw = childrenOf(element)
    const inline = inText && (name === 'Text' || name === 'Link')
    if (!inline && (name === 'Text' || name === 'Cell')) {
        const primitive = leafText(raw)
        if (primitive !== undefined) {
            const value =
                name === 'Text'
                    ? text(element.props as TextAttributes, primitive)
                    : cell(
                          element.props,
                          isBlank(primitive) ? emptyNodes : primitive,
                      )
            recordSource(element, value, evaluation)
            return {
                kind: name === 'Text' ? 'node' : 'cell',
                value,
                element,
            } as Item
        }
    }
    const children = isEmpty(raw)
        ? noItems
        : evaluateNode(raw, scope, evaluation, name === 'Text' || inline)
    if (inline) {
        return children instanceof Promise
            ? children.then((items) =>
                  buildInline(name, element, items, evaluation),
              )
            : buildInline(name, element, children, evaluation)
    }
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
function customCellOf(
    items: readonly Item[],
    column: number,
    parent: PdfElement,
): TableCellInput {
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
function withCustomCells(
    attributes: DataTableAttributes<object, unknown>,
    cells: CustomCellItems | undefined,
    parent: PdfElement,
): DataTableAttributes<object> {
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
    function evaluateProp(
        value: unknown,
        store: (items: Item[]) => void,
    ): void {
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
function regionNode(
    items: readonly Item[],
    parent: PdfElement,
): NodeInput | undefined {
    const nodes = collectChildren('node', items, parent)
    if (nodes.length <= 1) return nodes[0]
    return view({}, nodes)
}

/** The page's header, footer and variants from their evaluated items. */
function pageRegions(
    props: PageAttributes,
    regions: RegionItems | undefined,
    parent: PdfElement,
): Parameters<typeof page>[0] {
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

function buildInline(
    name: 'Text' | 'Link',
    element: PdfElement,
    items: readonly Item[],
    evaluation: Evaluation,
): Item {
    const props = element.props as TextAttributes | LinkAttributes
    const value: Extract<TextPart, { t: 'span' }> = {
        t: 'span',
        text: textContent(textOf(items, element)),
        ...inlineTextFields(props, name, sourceOf(element)),
    }
    if (name === 'Link') value.href = linkDestination(props as LinkAttributes)
    recordSource(element, value, evaluation)
    return { kind: 'text-part', value, element }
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
    let kind: Exclude<Item['kind'], 'text'> = 'node'
    let value: Exclude<Item['value'], string>
    switch (name) {
        case 'Document':
            kind = 'document'
            value = document(props, collectChildren('page', items, element))
            break
        case 'Page':
            kind = 'page'
            value = page(
                pageRegions(props, regions, element),
                collectChildren('node', items, element),
            )
            break
        case 'View':
            value = view(props, collectChildren('node', items, element))
            break
        case 'Text':
            value = text(props as TextAttributes, textOf(items, element))
            break
        case 'Image':
            noChildren(items, element)
            value = image(props as ImageAttributes)
            break
        case 'Svg':
            noChildren(items, element)
            value = svg(props as SvgAttributes)
            break
        case 'Link':
            value = link(
                props as LinkAttributes,
                collectChildren('node', items, element),
            )
            break
        case 'Anchor':
            noChildren(items, element)
            value = anchor(props as AnchorAttributes)
            break
        case 'PageBreak':
            noChildren(items, element)
            value = pageBreak()
            break
        case 'Keep':
            value = keep(props, collectChildren('node', items, element))
            break
        case 'Table': {
            const tableProps =
                (props as TableAttributes).data !== undefined
                    ? withCustomCells(
                          props as DataTableAttributes<object, unknown>,
                          cells,
                          element,
                      )
                    : (props as TableAttributes)
            value = table(
                tableProps as TableAttributes,
                collectChildren('row', items, element),
            )
            break
        }
        case 'Row':
            kind = 'row'
            value = row(props, collectChildren('cell', items, element))
            break
        case 'Cell':
            kind = 'cell'
            value = cell(props, cellContentOf(items, element))
            break
        case 'PageNumber':
        case 'PageReference':
        case 'TotalPages':
        case 'Marker':
            noChildren(items, element)
            kind = 'text-part'
            value = pageFields[name](props)
            break
        default: {
            const unreachable: never = name
            throw new TypeError(
                `Unknown built-in component ${String(unreachable)}`,
            )
        }
    }
    recordSource(element, value, evaluation)
    return { kind, value, element } as Item
}

function misplaced(item: Item, parent: PdfElement): RentnerPdfError {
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
        case 'text-part':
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
function cellContentOf(
    items: readonly Item[],
    parent: PdfElement,
): readonly NodeInput[] | TextInput {
    let hasContent = false
    for (const item of items) {
        if (!isContent(item)) continue
        if (item.kind !== 'text' && item.kind !== 'text-part') {
            return collectChildren('node', items, parent)
        }
        hasContent = true
    }
    return hasContent ? textOf(items, parent) : emptyNodes
}

/** `Image`, `Svg`, `Anchor` and `PageBreak` render no children; blank text is ignored. */
function noChildren(items: readonly Item[], parent: PdfElement): void {
    for (const child of items) {
        if (!isContent(child)) continue
        throw invalid(
            `<${componentName(parent.type)}> has no children; found ${describeItem(child)}`,
            (child.kind === 'text' ? undefined : sourceOf(child.element)) ??
                sourceOf(parent),
        )
    }
}

function textOf(items: readonly Item[], parent: PdfElement): TextInput {
    const parts: TextPart[] = []
    for (const item of items) {
        if (item.kind === 'text' || item.kind === 'text-part') {
            parts.push(item.value)
        } else {
            throw invalid(
                `<${componentName(parent.type)}> accepts strings, numbers, placeholders and inline <Text> or <Link> elements. Found ${describeItem(item)}.`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
    }
    return parts
}

const pathSegment = /[^.[\]]+/g

/** Finds the JSX source of the deepest element along an IR path. */
function locate(
    root: DocumentInput,
    path: string,
    elements: WeakMap<object, PdfElement>,
): SourceLocation | undefined {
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

function finish(items: readonly Item[], evaluation: Evaluation): Evaluated {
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
 * The scope that tells documents with `eInvoice` how to check their XML.
 * Callers of `evaluate()` pass it, so that only their bundles contain it.
 */
export function invoiceScope(check: InvoiceXmlCheck): Scope {
    return {
        context: InvoiceCheckContext as Scope['context'],
        value: check,
        parent: null,
    }
}

/**
 * Evaluates an element tree; components may be `async`. When `signal`
 * aborts, no further component runs and the promise rejects with `ABORTED`
 * at once; components already running are not interrupted, and what they
 * return is discarded. The tree is in `scope` from its start, such as an
 * `invoiceScope()`; without one, a document with `eInvoice` validates its
 * XML on this thread.
 */
export async function evaluate(
    element: PdfElement,
    signal?: AbortSignal,
    scope: Scope | null = null,
): Promise<Evaluated> {
    throwIfAborted(signal)
    const evaluation: Evaluation = { sync: false, elements: undefined, signal }
    let items = evaluateNode(element, scope, evaluation)
    if (items instanceof Promise) items = await raceAbort(items, signal)
    else if (signal) {
        // The caller can still abort immediately after starting a synchronous tree.
        await evaluationCheckpoint
        throwIfAborted(signal)
    }
    return finish(items, evaluation)
}

/**
 * Evaluates an element tree synchronously; async components are errors. A
 * document with `eInvoice` validates its XML only with a module that is
 * loaded or loads at once.
 */
export function evaluateSync(element: PdfElement): Evaluated {
    const evaluation: Evaluation = {
        sync: true,
        elements: undefined,
        signal: undefined,
    }
    const items = evaluateNode(
        element,
        invoiceScope({ sync: true }),
        evaluation,
    )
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
