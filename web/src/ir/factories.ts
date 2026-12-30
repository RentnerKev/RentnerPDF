// Factories: the canonical IR builders. JSX elements are evaluated into
// these calls, and code without JSX can use them directly.
import { datasetOf } from '../components/dataset.ts'
import { fieldNode, isEmpty } from '../components/field-node.ts'
import { FIELD } from '../components/field-symbol.ts'
import { linkDestination } from '../components/inline-text.ts'
import { itemContent, listItemParts, listParts } from '../components/list.ts'
import { qrCodeParts } from '../components/qr-code.ts'
import { TINTED } from '../components/tinted.ts'
import { tocEntryParts } from '../components/toc-entry.ts'
import type { ItemEntryKind } from '../components/Types/list.types.ts'
import { markUnknown } from '../components/unknown-properties.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import type {
    AnchorAttributes,
    AttachmentAttributes,
    BookmarkInput,
    CellAttributes,
    DatasetAttributes,
    DataTableAttributes,
    DocumentAttributes,
    FormFieldAttributes,
    ImageAttributes,
    KeepAttributes,
    LabeledRunningTotals,
    LinkAttributes,
    ListAttributes,
    ListItemAttributes,
    MarkerAssignment,
    MarkerProps,
    NavigationAttributes,
    NoteAttributes,
    PageAttributes,
    PageNumberProps,
    PageReferenceProps,
    QrCodeProps,
    PageRegionProps,
    PageVariantProps,
    SvgAttributes,
    RowAttributes,
    RunningTotalsInput,
    TableAttributes,
    UntypedTableColumn,
    TextAttributes,
    TextMarkerAssignment,
    TextValue,
    TocEntryProps,
    TotalPagesProps,
    ViewAttributes,
} from '../components/Types/props.types.ts'
import type {
    Bookmark,
    Field,
    MarkerSet,
    Meta,
    NoteNode,
    Placeholder,
    RunningTotals,
    TextContent,
    TextNode,
    TextPart,
    TotalPagesField,
} from './ir.generated.ts'
import { isFileSource } from './file-source.ts'
import { pageVariantNames } from './page-variants.ts'
import type {
    AttachmentInput,
    CellNodeInput,
    DocumentInput,
    ImageNodeInput,
    LetterheadInput,
    LetterheadSource,
    NodeInput,
    PageInput,
    PageVariantInput,
    SvgNodeInput,
    RowNodeInput,
    TableColumnInput,
    TableNodeInput,
    ViewNodeInput,
} from './Types/input.types.ts'
import { IR_VERSION } from './version.ts'

/** A `Date` as ISO 8601 in UTC; an invalid date fails in the engine. */
function isoDate(date: Date | string): string {
    return typeof date === 'string' || Number.isNaN(date.getTime())
        ? String(date)
        : date.toISOString()
}

function meta(attributes: DocumentAttributes): Meta | undefined {
    const { keywords, lang, dir, creator, xmp } = attributes
    const result: Meta = {}
    for (const key of ['title', 'author', 'subject'] as const) {
        const value = attributes[key]
        if (value !== undefined) result[key] = value
    }
    if (keywords !== undefined) result.keywords = [...keywords]
    if (lang !== undefined) result.lang = lang
    if (dir !== undefined) result.dir = dir
    if (creator !== undefined) result.creator = creator
    for (const key of ['creationDate', 'modificationDate'] as const) {
        const value = attributes[key]
        if (value !== undefined) result[key] = isoDate(value)
    }
    if (xmp !== undefined) {
        result.xmp = Array.from(xmp, (schema) => ({
            ...schema,
            properties: schema.properties.map((property) => ({
                ...property,
                value:
                    typeof property.value === 'object'
                        ? [...property.value]
                        : property.value,
            })),
        }))
    }
    return Object.keys(result).length ? result : undefined
}

function bookmarkOf(input: BookmarkInput): false | Bookmark {
    if (input === false) return false
    if (typeof input === 'string') return { title: input }
    const result: Bookmark = {}
    if (input.title !== undefined) result.title = input.title
    if (input.level !== undefined) result.level = input.level
    return result
}

/** Copies `marker` onto an IR node as its `markers`. */
function markersOf(
    input:
        | string
        | MarkerAssignment
        | TextMarkerAssignment
        | readonly (string | MarkerAssignment | TextMarkerAssignment)[]
        | undefined,
): MarkerSet[] | undefined {
    if (input === undefined) return undefined
    const entries = (Array.isArray(input) ? input : [input]) as readonly (
        string | TextMarkerAssignment
    )[]
    return entries.map((entry) =>
        typeof entry === 'string'
            ? { name: entry }
            : entry.value === undefined
              ? { name: entry.name }
              : { name: entry.name, value: entry.value },
    )
}

/** Copies the values of `data-*` attributes onto an IR node. */
function copyDataset(
    target: { dataset?: Readonly<Record<string, string>> },
    attributes: DatasetAttributes,
): void {
    const dataset = datasetOf(attributes)
    if (dataset !== undefined) target.dataset = dataset
}

/** Copies `id`, `data-*`, `bookmark` and `marker` (as its `markers`) onto an IR node. */
function navigation(
    target: {
        id?: string
        dataset?: Readonly<Record<string, string>>
        bookmark?: false | Bookmark
        markers?: readonly MarkerSet[]
    },
    attributes: NavigationAttributes & {
        readonly marker?: Parameters<typeof markersOf>[0]
    },
): void {
    const { id, bookmark } = attributes
    if (id !== undefined) target.id = id
    copyDataset(target, attributes)
    if (bookmark !== undefined) target.bookmark = bookmarkOf(bookmark)
    const markers = markersOf(attributes.marker)
    if (markers !== undefined) target.markers = markers
}

/** What a box contains: nodes and notes, which are shown in its corner. */
type BoxChild = NodeInput | NoteNode

/** Whether a child is a note: the only one without a kind. */
function isNote(child: unknown): child is NoteNode {
    return (
        typeof child === 'object' &&
        child !== null &&
        'text' in child &&
        !('t' in child)
    )
}

/** Puts the children into a box: nodes in their order, and apart from them the notes. */
function fill(
    target: { children?: readonly NodeInput[]; notes?: readonly NoteNode[] },
    children: readonly BoxChild[],
): void {
    const nodes: NodeInput[] = []
    const notes: NoteNode[] = []
    for (const child of children) {
        if (isNote(child)) notes.push(child)
        else nodes.push(child)
    }
    if (nodes.length > 0) target.children = nodes
    if (notes.length > 0) target.notes = notes
}

type TextObject = Exclude<TextPart, string>
type TextInputPart = TextValue | TextObject | NoteNode

/** A text's content: literals, placeholders, inline runs and notes. */
export type TextInput = TextInputPart | readonly TextInputPart[]

const textObjectKinds: ReadonlySet<unknown> = new Set([
    'pageNumber',
    'pageReference',
    'totalPages',
    'marker',
    'span',
    'note',
])

function isTextObject(value: unknown): value is TextObject {
    return (
        typeof value === 'object' &&
        value !== null &&
        textObjectKinds.has((value as { t?: unknown }).t)
    )
}

/**
 * Whether a cell's content is text (literals, placeholders and inline runs),
 * also with notes.
 */
function isTextInput(
    content: readonly BoxChild[] | TextInput,
): content is Exclude<TextInput, NoteNode> {
    if (!Array.isArray(content)) return !isNote(content)
    const parts = content.filter((part: unknown) => !isNote(part))
    return (
        parts.length > 0 &&
        parts.every(
            (part: unknown) => typeof part !== 'object' || isTextObject(part),
        )
    )
}

/** A value that is not text, for the error message. */
function describePart(part: unknown): string {
    if (part === null || part === undefined) return String(part)
    if (typeof part !== 'object') return `a ${typeof part}`
    const kind: unknown = Reflect.get(part, 't')
    return typeof kind === 'string' ? `a "${kind}" node` : 'an object'
}

/** Joins adjacent strings; plain text stays a string. */
export function textContent(input: TextInput): TextContent {
    if (typeof input === 'string') return input
    const given: readonly TextInputPart[] = Array.isArray(input)
        ? input
        : [input as TextInputPart]
    let text = ''
    let parts: TextPart[] | undefined
    for (const part of given as readonly unknown[]) {
        // Like JSX children, `null`, `undefined` and booleans render nothing.
        if (part === null || part === undefined || typeof part === 'boolean') {
            continue
        }
        if (isTextObject(part) || isNote(part)) {
            parts ??= []
            if (text !== '') parts.push(text)
            if (!('t' in part)) parts.push({ t: 'note', ...part })
            else {
                // Spans and notes stay the objects whose source is known.
                const kind: string = part.t
                const isKept = kind === 'span' || kind === 'note'
                parts.push(isKept ? part : { ...part })
            }
            text = ''
        } else if (
            typeof part === 'string' ||
            typeof part === 'number' ||
            typeof part === 'bigint'
        ) {
            text += String(part)
        } else {
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                `text accepts strings, numbers, placeholders, spans and notes; found ${describePart(part)}`,
            )
        }
    }
    if (parts === undefined) return text
    if (text !== '') parts.push(text)
    return parts
}

/** A letterhead with its page; without one, the file can stand on its own. */
export function letterheadOf(
    letterhead: LetterheadInput | LetterheadSource,
): LetterheadInput {
    if (
        letterhead instanceof Uint8Array ||
        letterhead instanceof ArrayBuffer ||
        isFileSource(letterhead)
    )
        return { src: letterhead }
    const { src, page: index } = letterhead
    return index === undefined ? { src } : { src, page: index }
}

function variantOf(variant: PageVariantProps<NodeInput>): PageVariantInput {
    const result: PageVariantInput = {}
    if (variant.header !== undefined) result.header = variant.header
    if (variant.footer !== undefined) result.footer = variant.footer
    if (variant.letterhead !== undefined) {
        result.letterhead =
            variant.letterhead === null
                ? null
                : letterheadOf(variant.letterhead)
    }
    return result
}

/** Builds an IR document from metadata and pages. */
export function document(
    attributes: DocumentAttributes = {},
    pages: readonly PageInput[] = [],
): DocumentInput & { v: number } {
    const documentMeta = meta(attributes)
    const result: DocumentInput & { v: number } = {
        v: IR_VERSION,
        ...(documentMeta && { meta: documentMeta }),
        pages: [...pages],
    }
    const {
        standard,
        attachments,
        formFields,
        facturX,
        tagged,
        debugLayout,
        hyphenation,
        initialView,
    } = attributes
    if (hyphenation !== undefined) {
        result.hyphenation = { ...hyphenation }
        const { exceptions } = hyphenation
        if (exceptions !== undefined) {
            result.hyphenation.exceptions = [...exceptions]
        }
    }
    if (standard !== undefined) {
        result.standards =
            typeof standard === 'string' ? [standard] : [...standard]
    }
    if (attachments !== undefined) {
        result.attachments = attachments.map(attachmentOf)
    }
    if (facturX !== undefined) result.facturX = { ...facturX }
    if (formFields !== undefined) {
        result.formFields = Array.from(formFields, (field) => ({
            ...field,
            rect: { ...field.rect },
        }))
    }
    if (tagged !== undefined) result.tagged = tagged
    if (debugLayout !== undefined) result.debugLayout = debugLayout
    if (initialView !== undefined) {
        // A copy of `true` would be a view without any settings.
        if (typeof initialView !== 'object' || Array.isArray(initialView)) {
            throw new RentnerPdfError(
                'INVALID_DOCUMENT',
                `initialView must be an object, such as { zoom: 'page-width', sidebar: 'outline' }; got ${JSON.stringify(initialView)}`,
                'initialView',
            )
        }
        result.initialView = { ...initialView }
    }
    return markUnknown('Document', attributes, result)
}

/** An attachment with its date as ISO 8601. */
function attachmentOf({
    modificationDate,
    ...rest
}: AttachmentAttributes): AttachmentInput {
    return modificationDate === undefined
        ? { ...rest }
        : { ...rest, modificationDate: isoDate(modificationDate) }
}

/**
 * Builds a page template from its attributes, header, footer, variants and
 * child nodes: `page({ footer: text(['Page ', pageNumber()]) }, [...])`.
 */
export function page(
    attributes: PageAttributes & PageRegionProps<NodeInput> = {},
    children: readonly BoxChild[] = [],
): PageInput {
    const result: PageInput = {}
    if (attributes.size !== undefined) result.size = attributes.size
    if (attributes.orientation !== undefined) {
        result.orientation = attributes.orientation
    }
    if (attributes.letterhead !== undefined) {
        result.letterhead = letterheadOf(attributes.letterhead)
    }
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.background !== undefined) {
        result.background = attributes.background
    }
    if (attributes.numbering !== undefined) {
        result.numbering = { ...attributes.numbering }
    }
    if (attributes.mirrorMargins !== undefined) {
        result.mirrorMargins = attributes.mirrorMargins
    }
    if (attributes.header !== undefined) result.header = attributes.header
    if (attributes.footer !== undefined) result.footer = attributes.footer
    for (const key of pageVariantNames) {
        const variant = attributes[key]
        if (variant !== undefined) result[key] = variantOf(variant)
    }
    fill(result, children)
    return markUnknown('Page', attributes, result)
}

/** Copies shared styling, language, direction and accessibility fields onto an IR node. */
function copyAttrs(
    target: Record<string, unknown>,
    attributes: {
        readonly className?: string
        readonly style?: unknown
        readonly role?: string
        readonly alt?: string
        readonly lang?: string
        readonly dir?: string
    },
): void {
    if (attributes.className !== undefined)
        target.className = attributes.className
    if (attributes.style !== undefined) target.style = attributes.style
    if (attributes.role !== undefined) target.role = attributes.role
    if (attributes.alt !== undefined) target.alt = attributes.alt
    if (attributes.lang !== undefined) target.lang = attributes.lang
    if (attributes.dir !== undefined) target.dir = attributes.dir
}

/** The view node of every component that renders a box. */
export function box(
    attributes: ViewAttributes,
    children: readonly BoxChild[],
): { t: 'view' } & ViewNodeInput {
    const result: { t: 'view' } & ViewNodeInput = { t: 'view' }
    copyAttrs(result, attributes)
    navigation(result, attributes)
    if (attributes.start !== undefined) result.start = attributes.start
    if (attributes.background !== undefined) {
        result.background = attributes.background
    }
    if (FIELD in attributes) result.field = attributes[FIELD] as Field
    fill(result, children)
    return result
}

/** Builds a view node (a block, flex or grid box) with its children. */
export function view(
    attributes: ViewAttributes = {},
    children: readonly BoxChild[] = [],
): { t: 'view' } & ViewNodeInput {
    return markUnknown('View', attributes, box(attributes, children))
}

/**
 * Builds a list with bullets, or numbers with `ordered`:
 * `list({ ordered: true }, [listItem({}, 'Remove the cover.')])`.
 */
export function list(
    attributes: ListAttributes = {},
    items: readonly BoxChild[] = [],
): { t: 'view' } & ViewNodeInput {
    return view(listParts({ ...attributes, children: items }), items)
}

function itemEntryKind(entry: BoxChild | TextInputPart): ItemEntryKind {
    if (isNote(entry)) return 'note'
    // Like JSX children, `null`, `undefined` and booleans render nothing.
    if (isEmpty(entry)) return 'blank'
    if (typeof entry === 'object') return isTextObject(entry) ? 'text' : 'node'
    return /\S/.test(String(entry)) ? 'text' : 'blank'
}

/**
 * Builds an item of a `list()`: a text, nodes, or both, for example
 * `listItem({}, ['Clean these parts:', list({}, …)])`. Text between nodes
 * becomes a paragraph.
 */
export function listItem(
    attributes: ListItemAttributes,
    content: TextInput | readonly (BoxChild | TextInputPart)[] = [],
): { t: 'view' } & ViewNodeInput {
    const entries = (Array.isArray(content) ? content : [content]) as readonly (
        BoxChild | TextInputPart
    )[]
    const children = itemContent<BoxChild | TextInputPart, BoxChild>(
        entries,
        itemEntryKind,
        (entry) => entry as BoxChild,
        (run) => text(run as TextInput),
    )
    return markUnknown(
        'ListItem',
        attributes,
        box(listItemParts(attributes), children),
    )
}

/**
 * Builds a text node: `text('Hello')`, `text({ className: 'text-sm' },
 * 'Hello')` or with placeholders and inline runs, for example
 * `text(['Page ', { t: 'span', role: 'strong', text: [pageNumber()] }])`.
 */
export function text(content: TextInput): { t: 'text' } & TextNode
export function text(
    attributes: TextAttributes,
    content?: TextInput,
): { t: 'text' } & TextNode
export function text(
    first: TextAttributes | TextInput,
    content: TextInput = '',
): { t: 'text' } & TextNode {
    if (
        typeof first !== 'object' ||
        Array.isArray(first) ||
        isTextObject(first) ||
        isNote(first)
    ) {
        return { t: 'text', text: textContent(first as TextInput) }
    }
    const attributes = first as TextAttributes
    const result: { t: 'text' } & TextNode = {
        t: 'text',
        text: textContent(content),
    }
    copyAttrs(result, attributes)
    navigation(result, attributes)
    return markUnknown('Text', attributes, result)
}

/** The number of the page the text is on: `text(['Page ', pageNumber()])`. */
export function pageNumber(attributes: PageNumberProps = {}): Placeholder {
    return markUnknown(
        'PageNumber',
        attributes,
        attributes.format === undefined
            ? { t: 'pageNumber' }
            : { t: 'pageNumber', format: attributes.format },
    )
}

/** The page number of a destination, for example `text(['See page ', pageReference({ target: 'terms' })])`. */
export function pageReference(attributes: PageReferenceProps): Placeholder {
    const { target, format } = attributes
    return markUnknown(
        'PageReference',
        attributes,
        format === undefined
            ? { t: 'pageReference', target }
            : { t: 'pageReference', target, format },
    )
}

/** The number of pages of the document, or of the template (`scope: 'section'`). */
export function totalPages(attributes: TotalPagesProps = {}): Placeholder {
    const result: { t: 'totalPages' } & TotalPagesField = { t: 'totalPages' }
    if (attributes.scope !== undefined) result.scope = attributes.scope
    if (attributes.format !== undefined) result.format = attributes.format
    return markUnknown('TotalPages', attributes, result)
}

/** The value of running marker `name` on the page, for example the chapter. */
export function marker(attributes: MarkerProps): Placeholder {
    const { name, select } = attributes
    return markUnknown(
        'Marker',
        attributes,
        select === undefined
            ? { t: 'marker', name }
            : { t: 'marker', name, select },
    )
}

/** The fields of a note besides its text. */
export function noteFields(attributes: NoteAttributes): Partial<NoteNode> {
    const { title, color, date } = attributes
    const result: Partial<NoteNode> = {}
    if (title !== undefined) result.title = title
    if (color !== undefined) result.color = color
    if (date !== undefined) result.date = isoDate(date)
    return result
}

/**
 * Builds a note, an icon that opens a comment: `note('Check the VAT ID')` or
 * `note({ title: 'Accounting' }, 'Check the VAT ID')`. It takes no space. In
 * a text it is next to the text before it, and as a child of a page, a box or
 * a cell in the top right corner.
 */
export function note(text: TextValue): NoteNode
export function note(attributes: NoteAttributes, text: TextValue): NoteNode
export function note(
    first: NoteAttributes | TextValue,
    content: TextValue = '',
): NoteNode {
    if (typeof first !== 'object') return { text: String(first) }
    return markUnknown('Note', first, {
        text: String(content),
        ...noteFields(first),
    })
}

function media<Kind extends 'image' | 'svg'>(
    t: Kind,
    attributes: ImageAttributes | SvgAttributes,
) {
    const result: Record<string, unknown> = { t, src: attributes.src }
    if (attributes.alt !== undefined) result.alt = attributes.alt
    if (TINTED in attributes) result.tinted = true
    copyAttrs(result, attributes)
    navigation(result, attributes)
    return markUnknown(t === 'image' ? 'Image' : 'Svg', attributes, result)
}

/**
 * Builds an image node from its bytes: `image({ src, alt: 'Logo',
 * className: 'w-32' })`. The bytes travel to the engine next to the JSON.
 */
export function image(attributes: ImageAttributes): {
    t: 'image'
} & ImageNodeInput {
    return media('image', attributes) as { t: 'image' } & ImageNodeInput
}

/**
 * Builds an SVG node from its markup or file bytes: `svg({ src: '<svg …>',
 * className: 'w-48' })`. The markup travels to the engine next to the JSON.
 */
export function svg(attributes: SvgAttributes): {
    t: 'svg'
} & SvgNodeInput {
    return media('svg', attributes) as { t: 'svg' } & SvgNodeInput
}

/** Builds the SVG node of a QR code: `qrCode({ value: 'https://example.com' })`. */
export function qrCode(attributes: QrCodeProps): {
    t: 'svg'
} & SvgNodeInput {
    return svg(qrCodeParts(attributes))
}

/**
 * Builds the view node of a form field with its label: `formField({ type:
 * 'text', name: 'city', label: 'City' })`. Only a button has children; without
 * any, it shows its label.
 */
export function formField(
    { type, ...attributes }: FormFieldAttributes,
    children: readonly BoxChild[] = [],
): { t: 'view' } & ViewNodeInput {
    const shown =
        type === 'button' && isEmpty(children)
            ? [text(attributes.label)]
            : children
    return fieldNode<BoxChild, { t: 'view' } & ViewNodeInput>(
        type,
        attributes,
        { view, text },
        shown,
    )
}

/**
 * Builds a link: a view with `href` around `children`, for example
 * `link({ href: 'https://example.com' }, [text('Website')])` or
 * `link({ href: '#terms' }, …)`.
 */
export function link(
    attributes: LinkAttributes,
    children: readonly BoxChild[] = [],
): { t: 'view' } & ViewNodeInput {
    return markUnknown('Link', attributes, {
        ...box(attributes, children),
        href: linkDestination(attributes),
    })
}

/** A clickable contents row for a node with the given id. */
export function tocEntry(props: TocEntryProps) {
    const { link: attributes, label, number, reference } = tocEntryParts(props)
    const { children: title, ...labelStyle } = label
    return {
        ...link(attributes),
        children: [
            text(labelStyle, title),
            text(number, pageReference(reference)),
        ] as const,
    }
}

/** Builds an anchor: an empty view with `id`, the target of `#id` links. */
export function anchor(
    attributes: AnchorAttributes,
): { t: 'view' } & ViewNodeInput {
    const { id, bookmark } = attributes
    return markUnknown('Anchor', attributes, box({ id, bookmark }, []))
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
    attributes: KeepAttributes = {},
    children: readonly BoxChild[] = [],
): { t: 'view' } & ViewNodeInput {
    const { withNext, className } = attributes
    const classes = ['break-inside-avoid']
    if (withNext === true) classes.push('break-after-avoid')
    if (className !== undefined && className !== '') classes.push(className)
    return markUnknown(
        'Keep',
        attributes,
        box({ ...attributes, className: classes.join(' ') }, children),
    )
}

/**
 * A data table column with its custom cells: `cell` rendered for every
 * row, `null` and `undefined` as plain cells.
 */
function dataColumnOf(
    { cell: render, ...column }: UntypedTableColumn,
    rows: unknown,
): TableColumnInput {
    // Without an array of rows, the encoder reports `data`.
    if (render === undefined || !Array.isArray(rows)) return column
    const cells = (rows as readonly object[]).map(
        (item, index) => render(item, index) ?? { t: 'cell' as const },
    )
    return { ...column, cells }
}

/** Both labels of the rows, from the `label` where a row has none of its own. */
function runningTotalsOf(input: RunningTotalsInput): RunningTotals {
    const {
        label,
        carryForwardLabel = label,
        broughtForwardLabel = label,
        ...rest
    }: Partial<LabeledRunningTotals> = typeof input === 'string'
        ? { label: input }
        : input
    // Without any label, the engine reports the missing one.
    return { carryForwardLabel, broughtForwardLabel, ...rest } as RunningTotals
}

/**
 * Builds a table from its rows: `table({ columns: [{ width: '1fr' },
 * { width: '30mm', align: 'right' }] }, [row({ header: true }, [...]),
 * ...])`. Header rows come first and footer rows last.
 *
 * With `data` it builds a data-driven table instead: `table({ data: items,
 * columns: [{ key: 'name', header: 'Item' }, ...] })`, one row per item.
 * Its `rows` mix in: header and footer rows, and body rows placed with
 * `before`; a column's `cell` renders its cells with `cell()`.
 */
export function table<Row extends object>(
    attributes: DataTableAttributes<Row>,
    rows?: readonly ({ t: 'row' } & RowNodeInput)[],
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
    if (attributes.data !== undefined) {
        const data = attributes
        // Without columns, the encoder reports the missing keys.
        if (data.columns !== undefined) {
            const columns = data.columns as readonly UntypedTableColumn[]
            result.columns = columns.map((column) =>
                dataColumnOf(column, data.data),
            )
        }
        result.data = data.data
        if (data.rowClassName !== undefined) {
            result.rowClassName = data.rowClassName
        }
        if (data.headerClassName !== undefined) {
            result.headerClassName = data.headerClassName
        }
        const { totals } = data
        if (totals !== undefined) {
            result.totals =
                typeof totals === 'string' ? { label: totals } : { ...totals }
        }
    } else if (attributes.columns !== undefined) {
        result.columns = attributes.columns.map((column) => ({ ...column }))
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
        result.runningTotals = runningTotalsOf(attributes.runningTotals)
    }
    if (attributes.splitRows !== undefined) {
        result.splitRows = attributes.splitRows
    }
    copyAttrs(result, attributes)
    navigation(result, attributes)
    if (rows.length > 0) result.children = [...rows]
    return markUnknown('Table', attributes, result)
}

/**
 * Builds a table row from its cells; `header` and `footer` mark the
 * section, and `before` places a body row among a data table's rows.
 */
export function row(
    attributes: RowAttributes = {},
    cells: readonly ({ t: 'cell' } & CellNodeInput)[] = [],
): { t: 'row' } & RowNodeInput {
    const result: { t: 'row' } & RowNodeInput = { t: 'row' }
    if (attributes.header !== undefined) result.header = attributes.header
    if (attributes.footer !== undefined) result.footer = attributes.footer
    if (attributes.before !== undefined) result.before = attributes.before
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.background !== undefined) {
        result.background = attributes.background
    }
    copyDataset(result, attributes)
    if (cells.length > 0) result.children = [...cells]
    return markUnknown('Row', attributes, result)
}

/**
 * Builds a table cell: `cell({ colSpan: 2 }, [text('Total')])`, or with
 * text directly: `cell({ className: 'font-bold' }, 'Total')` (also with
 * placeholders: `cell({}, ['Page ', pageNumber()])`). A cell with a `value`
 * and no content shows the value in its column's format.
 */
export function cell(
    attributes: CellAttributes = {},
    content: readonly BoxChild[] | TextInput = [],
): { t: 'cell' } & CellNodeInput {
    const result: { t: 'cell' } & CellNodeInput = { t: 'cell' }
    if (attributes.colSpan !== undefined) result.colSpan = attributes.colSpan
    if (attributes.rowSpan !== undefined) result.rowSpan = attributes.rowSpan
    if (attributes.value !== undefined) result.value = attributes.value
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.background !== undefined) {
        result.background = attributes.background
    }
    if (attributes.role !== undefined) result.role = attributes.role
    if (attributes.scope !== undefined) result.scope = attributes.scope
    if (attributes.lang !== undefined) result.lang = attributes.lang
    if (attributes.dir !== undefined) result.dir = attributes.dir
    copyDataset(result, attributes)
    if (isTextInput(content)) {
        result.children = [text(content)]
    } else {
        fill(result, isNote(content) ? [content] : content)
    }
    return markUnknown('Cell', attributes, result)
}
