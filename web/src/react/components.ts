// The React components of `@rentnerkev/pdf/react` (D-09): the same names and
// props as the own JSX runtime's components. Each one renders an `rpdf-*`
// custom element whose attributes are the IR fields the factories build from
// the props, so both paths produce the same IR. Bytes and table data go to
// the render's registry; the markup holds their indices.
import * as React from 'react'
import type { ReactElement, ReactNode } from 'react'
import { inlineTextFields, linkDestination } from '../components/inline-text.ts'
import { markReactComponent } from '../components/react-component.ts'
import { tocEntryParts } from '../components/toc-entry.ts'
import type { HostName } from '../components/Types/host.ts'
import type {
    AnchorProps,
    CellProps,
    DataTableAttributes,
    DataTableProps,
    DocumentAttributes,
    DocumentProps,
    ImageProps,
    KeepProps,
    LinkProps,
    MarkerProps,
    PageBreakProps,
    PageNumberProps,
    PageReferenceProps,
    PageProps,
    PageVariantProps,
    RowProps,
    SvgProps,
    TableProps,
    TextProps,
    TocEntryProps,
    TotalPagesProps,
    UntypedTableColumn,
    ViewProps,
} from '../components/Types/props.ts'
import {
    isAttachmentSource,
    isImageSource,
    isSvgSource,
    sourceMessages,
} from '../engine/assets.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { prepareInvoiceDocument } from '../invoice/document.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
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
    row,
    svg,
    table,
    text,
    totalPages,
    view,
} from '../ir/factories.ts'
import type { Attachment } from '../ir/ir.generated.ts'
import type { LetterheadInput } from '../ir/Types/input.ts'
import { markupProps } from './attributes.ts'
import { CellColumnContext } from './cell-column.ts'
import { InvoiceContext } from './invoice-context.ts'
import { RegistryContext, type RenderRegistry } from './registry.ts'

const invalid = (message: string): RentnerPdfError =>
    new RentnerPdfError('INVALID_DOCUMENT', message)

/** The owner stack of the element being rendered (React development builds). */
const ownerStack = (): string | undefined => {
    const capture: unknown = Reflect.get(React, 'captureOwnerStack')
    if (typeof capture !== 'function') return undefined
    const stack: unknown = capture()
    return typeof stack === 'string' && stack !== '' ? stack : undefined
}

/** An `rpdf-*` element with the IR fields as attributes. */
const element = (
    registry: RenderRegistry,
    tag: string,
    fields: object,
    ...children: ReactNode[]
): ReactElement => {
    const props: Record<string, string> = markupProps(fields)
    const stack = ownerStack()
    if (stack !== undefined) props.debug = registry.debugId(stack)
    return React.createElement(tag, props, ...children)
}

/** Whether children render nothing: nullish, booleans and blank strings. */
const isEmpty = (children: ReactNode): boolean => {
    if (children === null || children === undefined) return true
    if (typeof children === 'boolean') return true
    if (typeof children === 'string') return /^\s*$/.test(children)
    if (Array.isArray(children)) return children.every(isEmpty)
    return false
}

const describe = (node: ReactNode): string => {
    if (Array.isArray(node)) {
        return describe(node.find((child: ReactNode) => !isEmpty(child)))
    }
    if (React.isValidElement(node)) {
        const { type } = node
        const name =
            typeof type === 'string'
                ? type
                : typeof type === 'function' && type.name !== ''
                  ? type.name
                  : 'Anonymous'
        return `<${name}>`
    }
    return typeof node === 'string'
        ? `text ${JSON.stringify(node)}`
        : // oxlint-disable-next-line typescript/no-base-to-string -- describes any other node in the error message
          String(node)
}

/** `Image`, `Svg`, `Anchor`, `PageBreak` and the placeholders render no children. */
const noChildren = (name: HostName, props: object): void => {
    const children = (props as { children?: ReactNode }).children
    if (!isEmpty(children)) {
        throw invalid(`<${name}> has no children; found ${describe(children)}`)
    }
}

function useRenderRegistry(name: HostName): RenderRegistry {
    const registry = React.useContext(RegistryContext)
    if (registry === null) {
        throw invalid(
            `<${name}> from @rentnerkev/pdf/react renders only inside renderToPdf()`,
        )
    }
    return registry
}

/** Creates a component that renders markup with the render's registry. */
function component<P extends object>(
    name: HostName,
    render: (props: P, registry: RenderRegistry) => ReactElement,
): (props: P) => ReactElement {
    function Host(props: P): ReactElement {
        const registry = useRenderRegistry(name)
        return render(props, registry)
    }
    return markReactComponent(Host, name)
}

/** The descendants of a paragraph also include elements rendered by components. */
const InlineTextContext = /*#__PURE__*/ React.createContext(false)

const letterheadFields = (
    registry: RenderRegistry,
    { src, page: index }: LetterheadInput,
): { asset: number; page?: number } => {
    if (!isImageSource(src)) throw invalid(sourceMessages.letterhead)
    const asset = registry.asset(src)
    return index === undefined ? { asset } : { asset, page: index }
}

/**
 * The document's fields as markup attributes: the metadata, standards,
 * `tagged` and Factur-X descriptor, and attachments with their content in
 * the registry.
 */
const documentFields = (
    registry: RenderRegistry,
    attributes: DocumentAttributes,
): Record<string, unknown> => {
    const {
        meta,
        standards,
        attachments,
        formFields,
        facturX,
        tagged,
        hyphenation,
    } = document(attributes)
    const fields: Record<string, unknown> = {
        ...meta,
        standards,
        formFields,
        facturX,
        tagged,
        hyphenation,
    }
    if (attachments !== undefined) {
        const seen = new Map<unknown, number>()
        const encoded: Attachment[] = []
        for (const [index, { src, ...rest }] of attachments.entries()) {
            if (!isAttachmentSource(src)) {
                throw invalid(
                    `${sourceMessages.attachment} (at attachments[${index}].src)`,
                )
            }
            const occurrence = seen.get(src) ?? 0
            seen.set(src, occurrence + 1)
            encoded.push({
                asset: registry.attachment(src, occurrence),
                ...rest,
            })
        }
        fields.attachments = encoded
    }
    return fields
}

/** The root of every document: metadata and `Page` children. */
export const Document = /*#__PURE__*/ component<DocumentProps<ReactNode>>(
    'Document',
    ({ children, eInvoice, ...attributes }, registry) => {
        if (eInvoice === undefined) {
            return element(
                registry,
                'rpdf-document',
                documentFields(registry, attributes),
                children,
            )
        }
        const prepared = prepareInvoiceDocument(attributes, eInvoice)
        return element(
            registry,
            'rpdf-document',
            documentFields(registry, prepared.attributes),
            React.createElement(
                InvoiceContext.Provider,
                { value: prepared.presentation },
                children,
            ),
        )
    },
)

/**
 * A page template: size, orientation, page box styling (`p-page` for
 * margins), a `header` and `footer` on every page with `first`, `odd`,
 * `even` and `last` variants, and `numbering`. Content that does not fit
 * continues on further pages of the template.
 */
export const Page = /*#__PURE__*/ component<PageProps<ReactNode>>(
    'Page',
    (props, registry) => {
        const {
            children,
            header,
            footer,
            first,
            odd,
            even,
            last,
            letterhead,
            ...attributes
        } = props
        const fields: Record<string, unknown> = page(attributes)
        if (letterhead !== undefined) {
            fields.letterhead = letterheadFields(registry, letterhead)
        }
        // Header and footer elements render inside `rpdf-slot`s.
        const slots: ReactElement[] = []
        const slot = (name: string, content: ReactNode): void => {
            slots.push(React.createElement('rpdf-slot', { name }, content))
        }
        if (header !== undefined && header !== null) slot('header', header)
        if (footer !== undefined && footer !== null) slot('footer', footer)
        const variants: Record<
            string,
            PageVariantProps<ReactNode> | undefined
        > = {
            first,
            odd,
            even,
            last,
        }
        for (const key of pageVariantNames) {
            const variant = variants[key]
            if (typeof variant !== 'object' || variant === null) continue
            const value: Record<string, unknown> = {}
            if (variant.letterhead !== undefined) {
                value.letterhead =
                    variant.letterhead === null
                        ? null
                        : letterheadFields(registry, variant.letterhead)
            }
            fields[key] = value
            for (const region of ['header', 'footer'] as const) {
                const content = variant[region]
                // An empty slot removes the template's header or footer there.
                if (content !== undefined) slot(`${key}.${region}`, content)
            }
        }
        return element(registry, 'rpdf-page', fields, ...slots, children)
    },
)

/** A generic box: block, flex or grid container. */
export const View = /*#__PURE__*/ component<ViewProps<ReactNode>>(
    'View',
    (props, registry) =>
        element(registry, 'rpdf-view', view(props), props.children),
)

/** A paragraph of text, or an inline run inside a paragraph. */
export const Text = /*#__PURE__*/ markReactComponent(function Text(
    props: TextProps<ReactNode>,
): ReactElement {
    const registry = useRenderRegistry('Text')
    const inText = React.useContext(InlineTextContext)
    if (inText) {
        return element(
            registry,
            'rpdf-span',
            inlineTextFields(props, 'Text'),
            props.children,
        )
    }
    return element(
        registry,
        'rpdf-text',
        text(props),
        React.createElement(
            InlineTextContext.Provider,
            { value: true },
            props.children,
        ),
    )
}, 'Text')

/**
 * A raster image from bytes (PNG, JPEG, GIF, WebP), sized like an HTML
 * `<img>` with Tailwind's preflight.
 */
export const Image = /*#__PURE__*/ component<ImageProps>(
    'Image',
    (props, registry) => {
        noChildren('Image', props)
        const { src, ...fields } = image(props)
        if (!isImageSource(src)) throw invalid(sourceMessages.image)
        return element(registry, 'rpdf-image', {
            ...fields,
            asset: registry.asset(src),
        })
    },
)

/** An SVG drawn as vectors, from markup or `.svg` bytes; it sizes like an image. */
export const Svg = /*#__PURE__*/ component<SvgProps>(
    'Svg',
    (props, registry) => {
        noChildren('Svg', props)
        const { src, ...fields } = svg(props)
        if (!isSvgSource(src)) throw invalid(sourceMessages.svg)
        return element(registry, 'rpdf-svg', {
            ...fields,
            asset: registry.asset(src),
        })
    },
)

/** A clickable box, or a link that runs inline inside a paragraph. */
export const Link = /*#__PURE__*/ markReactComponent(function Link(
    props: LinkProps<ReactNode>,
): ReactElement {
    const registry = useRenderRegistry('Link')
    const inText = React.useContext(InlineTextContext)
    if (inText) {
        const fields = {
            ...inlineTextFields(props, 'Link'),
            href: linkDestination(props),
        }
        return element(registry, 'rpdf-span', fields, props.children)
    }
    return element(registry, 'rpdf-view', link(props), props.children)
}, 'Link')

/** An invisible link target: `<Anchor id="terms" />` is where `<Link href="#terms">` jumps. */
export const Anchor = /*#__PURE__*/ component<AnchorProps>(
    'Anchor',
    (props, registry) => {
        noChildren('Anchor', props)
        return element(registry, 'rpdf-view', anchor(props))
    },
)

/** Starts the content that follows it on a new page (`break-after-page`). */
export const PageBreak = /*#__PURE__*/ component<PageBreakProps>(
    'PageBreak',
    (props, registry) => {
        noChildren('PageBreak', props)
        return element(registry, 'rpdf-view', pageBreak())
    },
)

/**
 * Keeps its children together on one page when they fit on one: a box with
 * `break-inside-avoid`, plus `break-after-avoid` with `withNext`.
 */
export const Keep = /*#__PURE__*/ component<KeepProps<ReactNode>>(
    'Keep',
    (props, registry) =>
        element(registry, 'rpdf-view', keep(props), props.children),
)

/**
 * The custom cells of a data table, row by row: what the `cell` of a
 * column returns inside that column's context, or a plain `Cell` for
 * nothing. The engine places them by their `column` attribute.
 */
function customCells(
    data: unknown,
    columns: readonly UntypedTableColumn<ReactNode>[],
): ReactElement[] {
    const renderers = columns.flatMap(({ cell: render }, column) =>
        render === undefined ? [] : [{ column, render }],
    )
    if (renderers.length === 0 || !Array.isArray(data)) return []
    const cells: ReactElement[] = []
    for (const [index, item] of (data as readonly object[]).entries()) {
        for (const { column, render } of renderers) {
            const content = render(item, index)
            cells.push(
                React.createElement(
                    CellColumnContext.Provider,
                    { key: `${index}:${column}`, value: column },
                    isEmpty(content) ? React.createElement(Cell) : content,
                ),
            )
        }
    }
    return cells
}

/**
 * A table of `Row`s, or with `data` and `columns` a data-driven table: one
 * row per item, cells rendered natively from compact column data. `Row`
 * children mix into a data table's rows, and a column's `cell` renders its
 * cells with content of their own.
 */
export const Table = /*#__PURE__*/ component<
    TableProps<ReactNode> | DataTableProps<object, ReactNode>
>('Table', (props, registry) => {
    const { children, data } = props
    if (data === undefined) {
        return element(registry, 'rpdf-table', table(props), children)
    }
    const { columns: input, ...attributes } = props
    const source = (input ?? []) as readonly UntypedTableColumn<ReactNode>[]
    // The registry encodes columns once. The factory normalizes the remaining fields.
    const columns = source.map(({ cell: _render, ...column }) => column)
    const fields = table(attributes as DataTableAttributes<object>)
    return element(
        registry,
        'rpdf-table',
        Object.assign(fields, registry.dataTable(data, columns)),
        children,
        customCells(data, source),
    )
}) as <Row extends object>(
    props: TableProps<ReactNode> | DataTableProps<Row, ReactNode>,
) => ReactElement

/**
 * A table row; `header` and `footer` rows repeat on every page, and
 * `before` places a body row among a data table's rows.
 */
export const Row = /*#__PURE__*/ component<RowProps<ReactNode>>(
    'Row',
    (props, registry) => {
        const column = React.useContext(CellColumnContext)
        const { children } = props
        return element(
            registry,
            'rpdf-row',
            row(props),
            // Its cells are row cells, also inside a custom cell.
            column === undefined
                ? children
                : React.createElement(
                      CellColumnContext.Provider,
                      { value: undefined },
                      children,
                  ),
        )
    },
)

/**
 * A table cell spanning `colSpan` columns and `rowSpan` rows. Strings and
 * numbers become its text; `value` cells show a number in minor units.
 * Returned by a data table column's `cell`, it is that column's cell.
 */
export const Cell = /*#__PURE__*/ component<CellProps<ReactNode>>(
    'Cell',
    (props, registry) => {
        const column = React.useContext(CellColumnContext)
        const fields = cell(props)
        return element(
            registry,
            'rpdf-cell',
            column === undefined ? fields : Object.assign(fields, { column }),
            props.children,
        )
    },
)

/** The number of the page the text is on, inside a `Text`. */
export const PageNumber = /*#__PURE__*/ component<PageNumberProps>(
    'PageNumber',
    (props, registry) => {
        noChildren('PageNumber', props)
        return element(registry, 'rpdf-page-number', pageNumber(props))
    },
)

/** The page number of a destination, inside a `Text`. */
export const PageReference = /*#__PURE__*/ component<PageReferenceProps>(
    'PageReference',
    (props, registry) => {
        noChildren('PageReference', props)
        return element(registry, 'rpdf-page-reference', pageReference(props))
    },
)

/** A clickable contents row with the destination's page number. */
export const TocEntry = /*#__PURE__*/ markReactComponent(function TocEntry(
    props: TocEntryProps,
): ReactElement {
    const { link: linkProps, label, number, reference } = tocEntryParts(props)
    return React.createElement(
        Link,
        linkProps,
        React.createElement(Text, label),
        React.createElement(
            Text,
            number,
            React.createElement(PageReference, reference),
        ),
    )
}, 'TocEntry')

/** The number of pages of the document (or of the page template with `scope="section"`). */
export const TotalPages = /*#__PURE__*/ component<TotalPagesProps>(
    'TotalPages',
    (props, registry) => {
        noChildren('TotalPages', props)
        return element(registry, 'rpdf-total-pages', totalPages(props))
    },
)

/** The value of a running marker on the page, inside a `Text`. */
export const Marker = /*#__PURE__*/ component<MarkerProps>(
    'Marker',
    (props, registry) => {
        noChildren('Marker', props)
        return element(registry, 'rpdf-marker', marker(props))
    },
)
