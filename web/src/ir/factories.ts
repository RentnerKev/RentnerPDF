// Factories: the canonical IR builders. JSX elements are evaluated into
// these calls, and code without JSX can use them directly.
import type {
    AnchorAttributes,
    BookmarkInput,
    CellAttributes,
    DataTableAttributes,
    DocumentAttributes,
    ImageAttributes,
    KeepAttributes,
    LinkAttributes,
    NavigationAttributes,
    PageAttributes,
    SvgAttributes,
    RowAttributes,
    TableAttributes,
    TextAttributes,
    TextContent,
    ViewAttributes,
} from '../components/Types/props.ts'
import type { Bookmark, Meta, TextNode } from './ir.generated.ts'
import type {
    CellNodeInput,
    DocumentInput,
    ImageNodeInput,
    NodeInput,
    PageInput,
    SvgNodeInput,
    RowNodeInput,
    TableNodeInput,
    ViewNodeInput,
} from './Types/input.ts'
import { IR_VERSION } from './version.ts'

/** A `Date` as ISO 8601 in UTC; an invalid date fails in the engine. */
const isoDate = (date: Date | string): string =>
    typeof date === 'string' || Number.isNaN(date.getTime())
        ? String(date)
        : date.toISOString()

const meta = ({
    title,
    author,
    subject,
    keywords,
    lang,
    creator,
    creationDate,
}: DocumentAttributes): Meta | undefined => {
    const result: Meta = {}
    if (title !== undefined) result.title = title
    if (author !== undefined) result.author = author
    if (subject !== undefined) result.subject = subject
    if (keywords !== undefined) result.keywords = [...keywords]
    if (lang !== undefined) result.lang = lang
    if (creator !== undefined) result.creator = creator
    if (creationDate !== undefined) {
        result.creationDate = isoDate(creationDate)
    }
    return Object.keys(result).length === 0 ? undefined : result
}

const bookmarkOf = (input: BookmarkInput): Bookmark => {
    if (input === false) return { level: 0 }
    if (typeof input === 'string') return { title: input }
    const result: Bookmark = {}
    if (input.title !== undefined) result.title = input.title
    if (input.level !== undefined) result.level = input.level
    return result
}

/** Copies `id` and `bookmark` onto an IR node. */
const navigation = (
    target: { id?: string; bookmark?: Bookmark },
    { id, bookmark }: NavigationAttributes,
): void => {
    if (id !== undefined) target.id = id
    if (bookmark !== undefined) target.bookmark = bookmarkOf(bookmark)
}

/** Builds an IR document from metadata and pages. */
export function document(
    attributes: DocumentAttributes = {},
    pages: readonly PageInput[] = [],
): DocumentInput & { v: number } {
    const documentMeta = meta(attributes)
    return documentMeta === undefined
        ? { v: IR_VERSION, pages: [...pages] }
        : { v: IR_VERSION, meta: documentMeta, pages: [...pages] }
}

/** Builds a page from its attributes and its child nodes. */
export function page(
    attributes: PageAttributes = {},
    children: readonly NodeInput[] = [],
): PageInput {
    const result: PageInput = {}
    if (attributes.size !== undefined) result.size = attributes.size
    if (attributes.orientation !== undefined) {
        result.orientation = attributes.orientation
    }
    if (attributes.letterhead !== undefined) {
        const { src, page: index } = attributes.letterhead
        result.letterhead = index === undefined ? { src } : { src, page: index }
    }
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (children.length > 0) result.children = [...children]
    return result
}

/** Builds a view node (a block, flex or grid box) with its children. */
export function view(
    attributes: ViewAttributes = {},
    children: readonly NodeInput[] = [],
): { t: 'view' } & ViewNodeInput {
    const result: { t: 'view' } & ViewNodeInput = { t: 'view' }
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    if (attributes.lang !== undefined) result.lang = attributes.lang
    navigation(result, attributes)
    if (children.length > 0) result.children = [...children]
    return result
}

/**
 * Builds a text node: `text('Hello')` or
 * `text({ className: 'text-sm' }, 'Hello')`.
 */
export function text(content: TextContent): { t: 'text' } & TextNode
export function text(
    attributes: TextAttributes,
    content?: TextContent,
): { t: 'text' } & TextNode
export function text(
    first: TextAttributes | TextContent,
    content: TextContent = '',
): { t: 'text' } & TextNode {
    if (typeof first !== 'object') return { t: 'text', text: String(first) }
    const result: { t: 'text' } & TextNode = {
        t: 'text',
        text: String(content),
    }
    if (first.className !== undefined) result.className = first.className
    if (first.style !== undefined) result.style = first.style
    if (first.role !== undefined) result.role = first.role
    if (first.lang !== undefined) result.lang = first.lang
    if (first.alt !== undefined) result.alt = first.alt
    navigation(result, first)
    return result
}

/**
 * Builds an image node from its bytes: `image({ src, alt: 'Logo',
 * className: 'w-32' })`. The bytes travel to the engine next to the JSON.
 */
export function image(attributes: ImageAttributes): {
    t: 'image'
} & ImageNodeInput {
    const result: { t: 'image' } & ImageNodeInput = {
        t: 'image',
        src: attributes.src,
    }
    if (attributes.alt !== undefined) result.alt = attributes.alt
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    navigation(result, attributes)
    return result
}

/**
 * Builds an SVG node from its markup or file bytes: `svg({ src: '<svg …>',
 * className: 'w-48' })`. The markup travels to the engine next to the JSON.
 */
export function svg(attributes: SvgAttributes): {
    t: 'svg'
} & SvgNodeInput {
    const result: { t: 'svg' } & SvgNodeInput = {
        t: 'svg',
        src: attributes.src,
    }
    if (attributes.alt !== undefined) result.alt = attributes.alt
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    navigation(result, attributes)
    return result
}

/**
 * Builds a link: a view with `href` around `children`, for example
 * `link({ href: 'https://example.com' }, [text('Website')])` or
 * `link({ href: '#terms' }, …)`.
 */
export function link(
    { href, ...attributes }: LinkAttributes,
    children: readonly NodeInput[] = [],
): { t: 'view' } & ViewNodeInput {
    return { ...view(attributes, children), href }
}

/** Builds an anchor: an empty view with `id`, the target of `#id` links. */
export function anchor({
    id,
    bookmark,
}: AnchorAttributes): { t: 'view' } & ViewNodeInput {
    return bookmark === undefined ? view({ id }) : view({ id, bookmark })
}

/**
 * Builds a page break: an empty view with `break-after-page`, so the content
 * after it starts on a new page. At the end of the content it adds no page.
 */
export function pageBreak(): { t: 'view' } & ViewNodeInput {
    return { t: 'view', className: 'break-after-page' }
}

/**
 * Builds a keep-together group: a view with `break-inside-avoid` (and
 * `break-after-avoid` with `withNext`) around `children`. The classes come
 * first, so the group's own `className` can override them.
 */
export function keep(
    { withNext, className, ...attributes }: KeepAttributes = {},
    children: readonly NodeInput[] = [],
): { t: 'view' } & ViewNodeInput {
    const classes = ['break-inside-avoid']
    if (withNext === true) classes.push('break-after-avoid')
    if (className !== undefined && className !== '') classes.push(className)
    return view({ ...attributes, className: classes.join(' ') }, children)
}

/**
 * Builds a table from its rows: `table({ columns: [{ width: '1fr' },
 * { width: '30mm', align: 'right' }] }, [row({ header: true }, [...]),
 * ...])`. Header rows come first and footer rows last.
 *
 * With `data` it builds a data-driven table instead: `table({ data: items,
 * columns: [{ key: 'name', header: 'Item' }, ...] })`, one row per item.
 */
export function table<Row extends object>(
    attributes: DataTableAttributes<Row>,
): { t: 'table' } & TableNodeInput
export function table(
    attributes?: TableAttributes,
    rows?: readonly ({ t: 'row' } & RowNodeInput)[],
): { t: 'table' } & TableNodeInput
export function table(
    attributes: TableAttributes | DataTableAttributes<object> = {},
    rows: readonly ({ t: 'row' } & RowNodeInput)[] = [],
): { t: 'table' } & TableNodeInput {
    const result: { t: 'table' } & TableNodeInput = { t: 'table' }
    if (attributes.columns !== undefined) {
        result.columns = attributes.columns.map((column) => ({ ...column }))
    }
    if (attributes.data !== undefined) {
        const data = attributes as DataTableAttributes<object>
        result.data = data.data
        if (data.rowClassName !== undefined) {
            result.rowClassName = data.rowClassName
        }
        if (data.headerClassName !== undefined) {
            result.headerClassName = data.headerClassName
        }
        if (data.footer !== undefined) result.footer = { ...data.footer }
    }
    if (attributes.cellClassName !== undefined) {
        result.cellClassName = attributes.cellClassName
    }
    if (attributes.repeatHeader !== undefined) {
        result.repeatHeader = attributes.repeatHeader
    }
    if (attributes.repeatFooter !== undefined) {
        result.repeatFooter = attributes.repeatFooter
    }
    if (attributes.runningTotals !== undefined) {
        result.runningTotals = { ...attributes.runningTotals }
    }
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    if (attributes.lang !== undefined) result.lang = attributes.lang
    navigation(result, attributes)
    if (rows.length > 0) result.children = [...rows]
    return result
}

/** Builds a table row from its cells; `header` and `footer` mark the section. */
export function row(
    attributes: RowAttributes = {},
    cells: readonly ({ t: 'cell' } & CellNodeInput)[] = [],
): { t: 'row' } & RowNodeInput {
    const result: { t: 'row' } & RowNodeInput = { t: 'row' }
    if (attributes.header !== undefined) result.header = attributes.header
    if (attributes.footer !== undefined) result.footer = attributes.footer
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (cells.length > 0) result.children = [...cells]
    return result
}

/**
 * Builds a table cell: `cell({ colSpan: 2 }, [text('Total')])`, or with
 * text directly: `cell({ className: 'font-bold' }, 'Total')`. A cell with
 * a `value` and no content shows the value in its column's format.
 */
export function cell(
    attributes: CellAttributes = {},
    content: readonly NodeInput[] | TextContent = [],
): { t: 'cell' } & CellNodeInput {
    const result: { t: 'cell' } & CellNodeInput = { t: 'cell' }
    if (attributes.colSpan !== undefined) result.colSpan = attributes.colSpan
    if (attributes.rowSpan !== undefined) result.rowSpan = attributes.rowSpan
    if (attributes.value !== undefined) result.value = attributes.value
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    if (attributes.lang !== undefined) result.lang = attributes.lang
    const children =
        typeof content === 'object' ? [...content] : [text(content)]
    if (children.length > 0) result.children = children
    return result
}
