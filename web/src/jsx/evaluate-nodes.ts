// Builds the IR node of a built-in component from its evaluated children.
import { inlineTextFields, linkDestination } from '../components/inline-text.ts'
import { itemContent, listItemParts } from '../components/list.ts'
import type { ItemEntryKind } from '../components/Types/list.types.ts'
import { hasNoChildren, regionVariant } from '../components/page-regions.ts'
import { markUnknown } from '../components/unknown-properties.ts'
import type { HostName } from '../components/Types/host.types.ts'
import type {
    AnchorAttributes,
    DataTableAttributes,
    HeaderProps,
    ImageAttributes,
    LinkAttributes,
    MarkerProps,
    NoteAttributes,
    PageAttributes,
    PageReferenceProps,
    PageVariantName,
    PageVariantProps,
    SvgAttributes,
    TableAttributes,
    TableCellInput,
    TextAttributes,
    UntypedTableColumn,
} from '../components/Types/props.types.ts'
import type { RentnerPdfError } from '../engine/errors.ts'
import {
    anchor,
    box,
    cell,
    document,
    image,
    keep,
    link,
    marker,
    note,
    page,
    pageBreak,
    pageNumber,
    pageReference,
    row,
    svg,
    table,
    text,
    textContent,
    type TextInput,
    totalPages,
    view,
} from '../ir/factories.ts'
import type { NoteNode, Placeholder, TextPart } from '../ir/ir.generated.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import type { NodeInput } from '../ir/Types/input.types.ts'
import {
    componentName,
    describeItem,
    invalid,
    quote,
} from './evaluate-errors.ts'
import { hasSource, sourceOf } from './source.ts'
import type { PdfElement } from './Types/element.types.ts'
import type {
    CustomCellItems,
    Evaluation,
    Item,
    RegionItem,
    RegionItems,
} from './Types/evaluate.types.ts'

const pageFields = {
    PageNumber: pageNumber,
    PageReference: (props) => pageReference(props as PageReferenceProps),
    TotalPages: totalPages,
    Marker: (props) => marker(props as MarkerProps),
} satisfies Record<string, (props: PdfElement['props']) => Placeholder>

export const emptyNodes: readonly NodeInput[] = []

export function isBlank(value: string): boolean {
    if (value.length === 0) return true
    const first = value.charCodeAt(0)
    return !(first > 32 && first < 128) && /^\s*$/.test(value)
}

/** Whether an item is content: anything but blank JSX text. */
export function isContent(item: Item): boolean {
    return item.kind !== 'text' || !isBlank(item.value)
}

export function recordSource(
    element: PdfElement,
    value: object,
    evaluation: Evaluation,
): void {
    if (hasSource(element)) {
        evaluation.elements ??= new WeakMap()
        evaluation.elements.set(value, element)
    }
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
 * A header or footer node from evaluated items: one node as it is, several
 * or notes in a view; `undefined` without nodes.
 */
function regionNode(
    items: readonly Item[],
    parent: PdfElement,
): NodeInput | undefined {
    const nodes = collectChildren('node', items, parent)
    const [first] = nodes
    if (nodes.length <= 1 && (!first || 't' in first)) return first
    return view({}, nodes)
}

/** How a `Header` or `Footer` is written, for messages: `<Header on="first">`. */
function regionTag({ region, on }: RegionItem['value']): string {
    const name = region === 'header' ? 'Header' : 'Footer'
    return on === undefined ? `<${name}>` : `<${name} on="${on}">`
}

/** The page's header and footer props with its `Header`s and `Footer`s. */
function withRegions(
    props: RegionItems | undefined,
    children: readonly RegionItem[],
    parent: PdfElement,
): RegionItems | undefined {
    if (props === undefined || children.length === 0) return props
    type Regions = { header?: Item[] | null; footer?: Item[] | null }
    const { variants: given, ...template } = props
    const variants: Partial<Record<PageVariantName, Regions>> = { ...given }
    for (const { value, element } of children) {
        const { region, on, node } = value
        const target: Regions =
            on === undefined ? template : { ...variants[on] }
        if (target[region] !== undefined) {
            const prop = on === undefined ? region : `${on}.${region}`
            throw invalid(
                `<Page> has two ${region}s for the same pages. Keep one ${regionTag(value)}, and leave out the prop \`${prop}\` of <Page>.`,
                sourceOf(element) ?? sourceOf(parent),
            )
        }
        target[region] =
            node === undefined ? [] : [{ kind: 'node', value: node, element }]
        if (on !== undefined) variants[on] = target
    }
    return { ...template, variants }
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
        const source = (props as Record<string, unknown>)[key] as
            PageVariantProps<unknown> | undefined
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
        if (source?.letterhead !== undefined) {
            variant.letterhead = source.letterhead
        }
        attributes[key] = variant
    }
    return attributes
}

export function buildInline(
    name: 'Text' | 'Link',
    element: PdfElement,
    items: readonly Item[],
    evaluation: Evaluation,
): Item {
    const props = element.props as TextAttributes | LinkAttributes
    const value: Extract<TextPart, { t: 'span' }> = {
        t: 'span',
        text: textContent(textOf(items, element, evaluation)),
        ...inlineTextFields(props, name, sourceOf(element)),
    }
    if (name === 'Link') value.href = linkDestination(props as LinkAttributes)
    markUnknown(name, props, value)
    recordSource(element, value, evaluation)
    return { kind: 'text-part', value, element }
}

export function build(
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
        case 'Page': {
            kind = 'page'
            const placed = items.filter((item) => item.kind === 'region')
            value = page(
                pageRegions(
                    props,
                    withRegions(regions, placed, element),
                    element,
                ),
                collectChildren(
                    'node',
                    placed.length === 0
                        ? items
                        : items.filter((item) => item.kind !== 'region'),
                    element,
                ),
            )
            break
        }
        case 'Header':
        case 'Footer': {
            kind = 'region'
            const { on, children, background } = props as HeaderProps<unknown>
            const isEmpty = hasNoChildren(children) && background === undefined
            const node = isEmpty
                ? undefined
                : markUnknown(
                      name,
                      props,
                      box(props, collectChildren('node', items, element)),
                  )
            value = {
                region: name === 'Header' ? 'header' : 'footer',
                on: regionVariant(name, on, sourceOf(element)),
                node,
            }
            if (node !== undefined) recordSource(element, node, evaluation)
            break
        }
        case 'View':
            value = view(props, collectChildren('node', items, element))
            break
        case 'ListItem':
            value = markUnknown(
                name,
                props,
                box(
                    listItemParts(props),
                    itemContent(
                        items,
                        itemEntryKind,
                        (item) => nodeIn(item, element),
                        (run) => text(textOf(run, element, evaluation)),
                    ),
                ),
            )
            break
        case 'Text':
            value = text(
                props as TextAttributes,
                textOf(items, element, evaluation),
            )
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
            value = markUnknown(name, props, pageBreak())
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
            value = cell(props, cellContentOf(items, element, evaluation))
            break
        case 'PageNumber':
        case 'PageReference':
        case 'TotalPages':
        case 'Marker':
            noChildren(items, element)
            kind = 'text-part'
            value = pageFields[name](props)
            break
        case 'Note':
            kind = 'note'
            value = note(props as NoteAttributes, noteTextOf(items, element))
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
        const { role } = parent.props as { role?: unknown }
        if (parentName === 'View' && role === 'list') {
            return invalid(
                `The text of a list must be inside <ListItem>: found ${quote(item.value)}`,
                sourceOf(parent),
            )
        }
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
        case 'note':
            return invalid(
                parentName === 'Table' || parentName === 'Row'
                    ? `<${parentName}> children are ${parentName === 'Table' ? '<Row>' : '<Cell>'} elements; found ${describeItem(item)}`
                    : `${describeItem(item)} must be inside a <Page>; found it directly inside <Document>`,
                source,
            )
        case 'region':
            // A page takes its own: this one is in a prop such as `header`.
            return invalid(
                `${regionTag(item.value)} belongs directly inside <Page>; found it inside ${parentName === 'Page' ? 'a <Page> header or footer' : `<${parentName}>`}. Make it a child of <Page>; a fragment or a component of your own around it is fine.`,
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
/** Notes are where nodes are. */
type NoteIn<Kind> = Kind extends 'node' ? NoteNode : never
type ChildValue = {
    [Child in Item as Child['kind']]: Child['value'] | NoteIn<Child['kind']>
}

/** Collects children of one kind and ignores blank JSX text between them. */
function collectChildren<Kind extends ChildKind>(
    kind: Kind,
    items: readonly Item[],
    parent: PdfElement,
): ChildValue[Kind][] {
    const children: ChildValue[Kind][] = []
    for (const item of items) {
        if (item.kind === kind || (item.kind === 'note' && kind === 'node')) {
            children.push(item.value as ChildValue[Kind])
        } else if (isContent(item)) {
            throw misplaced(item, parent)
        }
    }
    return children
}

function itemEntryKind(item: Item): ItemEntryKind {
    if (item.kind === 'text') return isBlank(item.value) ? 'blank' : 'text'
    if (item.kind === 'text-part') return 'text'
    return item.kind === 'note' ? 'note' : 'node'
}

/** The node or note of an item, or an error for what cannot be in a box. */
function nodeIn(item: Item, parent: PdfElement): NodeInput | NoteNode {
    if (item.kind === 'node' || item.kind === 'note') return item.value
    throw misplaced(item, parent)
}

/**
 * A cell's content: content nodes, or strings, numbers and placeholders
 * joined into one text node (blank text alone is no content).
 */
function cellContentOf(
    items: readonly Item[],
    parent: PdfElement,
    evaluation: Evaluation,
): readonly (NodeInput | NoteNode)[] | TextInput {
    let hasText = false
    for (const item of items) {
        if (!isContent(item) || item.kind === 'note') continue
        if (item.kind !== 'text' && item.kind !== 'text-part') {
            return collectChildren('node', items, parent)
        }
        hasText = true
    }
    return hasText
        ? textOf(items, parent, evaluation)
        : collectChildren('node', items, parent)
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

/** The text of a note, whose children are only strings and numbers. */
function noteTextOf(items: readonly Item[], parent: PdfElement): string {
    let content = ''
    for (const item of items) {
        if (item.kind !== 'text') {
            throw invalid(
                `<Note> contains only text; found ${describeItem(item)}`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
        content += item.value
    }
    return content
}

function textOf(
    items: readonly Item[],
    parent: PdfElement,
    evaluation: Evaluation,
): TextInput {
    const parts: (TextPart | NoteNode)[] = []
    for (const item of items) {
        if (item.kind === 'text' || item.kind === 'text-part') {
            parts.push(item.value)
        } else if (item.kind === 'note') {
            // The part is an object of its own, with the same source.
            const part: TextPart = { t: 'note', ...item.value }
            recordSource(item.element, part, evaluation)
            parts.push(part)
        } else if (item.kind === 'region') {
            throw misplaced(item, parent)
        } else {
            throw invalid(
                `<${componentName(parent.type)}> accepts strings, numbers, placeholders, notes and inline <Text> or <Link> elements. Found ${describeItem(item)}.`,
                sourceOf(item.element) ?? sourceOf(parent),
            )
        }
    }
    return parts
}
