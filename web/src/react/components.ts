// The React components of `@rentnerkev/pdf/react` (D-09): the same names and
// props as the own JSX runtime's components. Each one renders an `rpdf-*`
// custom element whose attributes are the IR fields the factories build from
// the props, so both paths produce the same IR. Bytes and table data go to
// the render's registry; the markup holds their indices.
import * as React from 'react'
import type { ReactElement, ReactNode } from 'react'
import { datasetOf } from '../components/dataset.ts'
import { fieldNode, isEmpty } from '../components/field-node.ts'
import { inlineTextFields, linkDestination } from '../components/inline-text.ts'
import { hasOwnText, listItemParts, listParts } from '../components/list.ts'
import { hasNoChildren, regionVariant } from '../components/page-regions.ts'
import { qrCodeParts } from '../components/qr-code.ts'
import { markReactComponent } from '../components/react-component.ts'
import { tocEntryParts } from '../components/toc-entry.ts'
import { unknownProperties } from '../components/unknown-properties.ts'
import type { ComponentName } from '../components/Types/unknown-properties.types.ts'
import type {
    AnchorProps,
    ButtonFieldProps,
    CellProps,
    CheckboxFieldProps,
    DataTableAttributes,
    DataTableProps,
    DocumentAttributes,
    DocumentProps,
    FooterProps,
    HeaderProps,
    ImageProps,
    KeepProps,
    LinkProps,
    ListFieldProps,
    ListItemProps,
    ListProps,
    MarkerProps,
    NoteProps,
    PageBreakProps,
    PageNumberProps,
    PageReferenceProps,
    PageProps,
    PageVariantProps,
    QrCodeProps,
    RadioFieldProps,
    RowProps,
    SelectFieldProps,
    SvgProps,
    TableProps,
    TextFieldProps,
    TextProps,
    TocEntryProps,
    TotalPagesProps,
    UntypedTableColumn,
    ViewProps,
} from '../components/Types/props.types.ts'
import {
    isAttachmentSource,
    isFileBytes,
    sourceMessages,
} from '../engine/assets.ts'
import { checkEncryptable } from '../engine/encryption.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { prepareInvoiceDocument } from '../invoice/document.ts'
import { pageVariantNames } from '../ir/page-variants.ts'
import {
    anchor,
    document,
    image,
    keep,
    letterheadOf,
    link,
    marker,
    noteFields,
    page,
    pageBreak,
    pageNumber,
    pageReference,
    svg,
    table,
    text,
    totalPages,
    view,
} from '../ir/factories.ts'
import type { Attachment, Field } from '../ir/ir.generated.ts'
import type {
    BackgroundSource,
    LetterheadInput,
    LetterheadSource,
    SvgNodeInput,
} from '../ir/Types/input.types.ts'
import { attributeValue, markupProps } from './attributes.ts'
import { CellColumnContext } from './cell-column.ts'
import { InvoiceContext } from './invoice-context.ts'
import { RegistryContext, type RenderRegistry } from './registry.ts'

function invalid(message: string): RentnerPdfError {
    return new RentnerPdfError('INVALID_DOCUMENT', message)
}

const captureOwnerStack: (() => unknown) | undefined = (() => {
    const capture: unknown = Reflect.get(React, 'captureOwnerStack')
    return typeof capture === 'function'
        ? (capture as () => unknown)
        : undefined
})()

/** The owner stack of the element being rendered (React development builds). */
function ownerStack(): string | undefined {
    if (captureOwnerStack === undefined) return undefined
    const stack: unknown = captureOwnerStack()
    return typeof stack === 'string' && stack !== '' ? stack : undefined
}

/** An `rpdf-*` element with the IR fields as attributes (no children). */
function element0(
    registry: RenderRegistry,
    tag: string,
    fields: object,
): ReactElement {
    const props: Record<string, string> = markupProps(fields)
    const stack = ownerStack()
    if (stack !== undefined) props.debug = registry.debugId(stack)
    return React.createElement(tag, props)
}

/** An `rpdf-*` element with the IR fields as attributes and one child slot. */
function element1(
    registry: RenderRegistry,
    tag: string,
    fields: object,
    children: ReactNode,
): ReactElement {
    const props: Record<string, string> = markupProps(fields)
    const stack = ownerStack()
    if (stack !== undefined) props.debug = registry.debugId(stack)
    return React.createElement(tag, props, children)
}

/** An `rpdf-*` element with pre-built markup attributes and one child slot. */
function rawElement1(
    registry: RenderRegistry,
    tag: string,
    props: Record<string, string> | null,
    children: ReactNode,
): ReactElement {
    const stack = ownerStack()
    if (stack !== undefined) {
        const withDebug = props ?? {}
        withDebug.debug = registry.debugId(stack)
        return React.createElement(tag, withDebug, children)
    }
    return React.createElement(tag, props, children)
}

/** An `rpdf-*` element with the IR fields as attributes and variadic children. */
function element(
    registry: RenderRegistry,
    tag: string,
    fields: object,
    ...children: ReactNode[]
): ReactElement {
    const props: Record<string, string> = markupProps(fields)
    const stack = ownerStack()
    if (stack !== undefined) props.debug = registry.debugId(stack)
    return React.createElement(tag, props, ...children)
}

/**
 * Whether `children` may contain a React component or element that reads
 * `InlineTextContext`; primitive text and arrays of primitives never do.
 */
function needsInlineContext(children: ReactNode): boolean {
    if (children === null || children === undefined) return false
    const kind = typeof children
    if (kind === 'string' || kind === 'number' || kind === 'boolean') {
        return false
    }
    if (Array.isArray(children)) {
        for (let index = 0; index < children.length; index += 1) {
            if (needsInlineContext(children[index])) return true
        }
        return false
    }
    return true
}

/**
 * Direct `rpdf-*` props for `View` and outer `Text` when neither `bookmark`
 * nor `marker` is set, avoiding intermediate IR objects and `Object.entries`.
 */
function simpleBoxProps(
    props: ViewProps<ReactNode> | TextProps<ReactNode>,
): Record<string, string> | null {
    let out: Record<string, string> | null = null
    if (props.className !== undefined) {
        out ??= {}
        out.className = attributeValue(props.className)
    }
    if (props.style !== undefined) {
        out ??= {}
        out['style-json'] = JSON.stringify(props.style)
    }
    if (props.role !== undefined) {
        out ??= {}
        out.role = attributeValue(props.role)
    }
    if (props.alt !== undefined) {
        out ??= {}
        out.alt = attributeValue(props.alt)
    }
    if (props.lang !== undefined) {
        out ??= {}
        out.lang = attributeValue(props.lang)
    }
    if (props.dir !== undefined) {
        out ??= {}
        out.dir = attributeValue(props.dir)
    }
    if (props.id !== undefined) {
        out ??= {}
        out.id = attributeValue(props.id)
    }
    const dataset = datasetOf(props)
    if (dataset !== undefined) {
        out ??= {}
        out.dataset = attributeValue(dataset)
    }
    return out
}

/** `fields` with the asset index of the image in its `background`. */
function withBackground(
    registry: RenderRegistry,
    fields: { background?: BackgroundSource },
): object {
    const { background } = fields
    if (background === undefined) return fields
    return {
        ...fields,
        background: registry.picture('background', background, invalid),
    }
}

function rowProps(
    props: RowProps<ReactNode>,
    registry: RenderRegistry,
): Record<string, string> | null {
    let out: Record<string, string> | null = null
    if (props.header !== undefined) {
        out ??= {}
        out.header = attributeValue(props.header)
    }
    if (props.footer !== undefined) {
        out ??= {}
        out.footer = attributeValue(props.footer)
    }
    if (props.before !== undefined) {
        out ??= {}
        out.before = attributeValue(props.before)
    }
    if (props.className !== undefined) {
        out ??= {}
        out.className = attributeValue(props.className)
    }
    if (props.style !== undefined) {
        out ??= {}
        out['style-json'] = JSON.stringify(props.style)
    }
    if (props.background !== undefined) {
        out ??= {}
        out.background = String(
            registry.picture('background', props.background, invalid),
        )
    }
    const dataset = datasetOf(props)
    if (dataset !== undefined) {
        out ??= {}
        out.dataset = attributeValue(dataset)
    }
    return out
}

function cellProps(
    props: CellProps<ReactNode>,
    column: number | undefined,
    registry: RenderRegistry,
): Record<string, string> | null {
    let out: Record<string, string> | null = null
    if (props.colSpan !== undefined) {
        out ??= {}
        out['col-span'] = attributeValue(props.colSpan)
    }
    if (props.rowSpan !== undefined) {
        out ??= {}
        out['row-span'] = attributeValue(props.rowSpan)
    }
    if (props.value !== undefined) {
        out ??= {}
        out.value = attributeValue(props.value)
    }
    if (props.className !== undefined) {
        out ??= {}
        out.className = attributeValue(props.className)
    }
    if (props.style !== undefined) {
        out ??= {}
        out['style-json'] = JSON.stringify(props.style)
    }
    if (props.role !== undefined) {
        out ??= {}
        out.role = attributeValue(props.role)
    }
    if (props.background !== undefined) {
        out ??= {}
        out.background = String(
            registry.picture('background', props.background, invalid),
        )
    }
    if (props.scope !== undefined) {
        out ??= {}
        out.scope = attributeValue(props.scope)
    }
    if (props.lang !== undefined) {
        out ??= {}
        out.lang = attributeValue(props.lang)
    }
    if (props.dir !== undefined) {
        out ??= {}
        out.dir = attributeValue(props.dir)
    }
    if (column !== undefined) {
        out ??= {}
        out.column = String(column)
    }
    const dataset = datasetOf(props)
    if (dataset !== undefined) {
        out ??= {}
        out.dataset = attributeValue(dataset)
    }
    return out
}

function describe(node: ReactNode): string {
    if (Array.isArray(node)) {
        return describe(node.find((child: ReactNode) => !hasNoChildren(child)))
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
        : // eslint-disable-next-line @typescript-eslint/no-base-to-string -- describes any other node in the error message
          String(node)
}

/** `Image`, `Svg`, `Anchor`, `PageBreak` and the placeholders render no children. */
function noChildren(name: ComponentName, props: object): void {
    const children = (props as { children?: ReactNode }).children
    if (!hasNoChildren(children)) {
        throw invalid(`<${name}> has no children; found ${describe(children)}`)
    }
}

function useRenderRegistry(name: ComponentName): RenderRegistry {
    const registry = React.useContext(RegistryContext)
    if (registry === null) {
        throw invalid(
            `<${name}> from @rentnerkev/pdf/react renders only inside renderToPdf()`,
        )
    }
    registry.onComponent?.()
    return registry
}

/**
 * Records the unknown properties of the component that rendered `element`.
 * The engine finds the element's path by its `debug` id.
 */
function checked(
    name: ComponentName,
    props: object,
    element: ReactElement,
    registry: RenderRegistry,
): ReactElement {
    const unknown = unknownProperties(name, props)
    if (unknown === undefined) return element
    const rendered = element as ReactElement<{ debug?: string }>
    const { debug = registry.debugId() } = rendered.props
    registry.unknown.set(debug, unknown)
    return React.cloneElement(rendered, { debug })
}

/** Creates a component that renders markup with the render's registry. */
function component<P extends object>(
    name: ComponentName,
    render: (props: P, registry: RenderRegistry) => ReactElement,
): (props: P) => ReactElement {
    function Host(props: P): ReactElement {
        const registry = useRenderRegistry(name)
        return checked(name, props, render(props, registry), registry)
    }
    return markReactComponent(Host, name)
}

/** The descendants of a paragraph also include elements rendered by components. */
const InlineTextContext = /*#__PURE__*/ React.createContext(false)

function letterheadFields(
    registry: RenderRegistry,
    letterhead: LetterheadInput | LetterheadSource,
): { asset: number; page?: number } {
    const { src, page: index } = letterheadOf(letterhead)
    const pdf = registry.read(src, 'letterhead src', invalid)
    if (!isFileBytes(pdf)) throw invalid(sourceMessages.letterhead)
    const asset = registry.asset(pdf)
    return index === undefined ? { asset } : { asset, page: index }
}

/**
 * The document's fields as markup attributes: the metadata, standards,
 * `tagged` and Factur-X descriptor, and attachments with their content in
 * the registry.
 */
function documentFields(
    registry: RenderRegistry,
    attributes: DocumentAttributes,
): Record<string, unknown> {
    const {
        meta,
        standards,
        attachments,
        formFields,
        facturX,
        tagged,
        debugLayout,
        hyphenation,
        initialView,
    } = document(attributes)
    if (registry.encrypted) checkEncryptable({ standards, facturX })
    const fields: Record<string, unknown> = {
        ...meta,
        standards,
        formFields,
        facturX,
        tagged,
        debugLayout: registry.debugLayout ?? debugLayout,
        hyphenation,
        initialView,
    }
    if (attachments !== undefined) {
        const seen = new Map<unknown, number>()
        const encoded: Attachment[] = []
        for (const [index, { src, ...rest }] of attachments.entries()) {
            function wrong(message: string): RentnerPdfError {
                return invalid(`${message} (at attachments[${index}].src)`)
            }
            const content = registry.read(src, 'attachment src', wrong)
            if (!isAttachmentSource(content))
                throw wrong(sourceMessages.attachment)
            const occurrence = seen.get(content) ?? 0
            seen.set(content, occurrence + 1)
            encoded.push({
                asset: registry.attachment(content, occurrence),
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
        const prepared = prepareInvoiceDocument(
            attributes,
            eInvoice,
            registry.invoiceCheck,
        )
        // React renders the document again once the validation has settled.
        if (prepared.validation !== undefined) React.use(prepared.validation)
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
 * margins), a `Header` and `Footer` on every page, letterheads, `first`,
 * `odd`, `even` and `last` variants, and `numbering`. Content that does not
 * fit continues on further pages of the template.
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
        const fields: Record<string, unknown> = {
            ...withBackground(registry, page(attributes)),
        }
        if (letterhead !== undefined) {
            fields.letterhead = letterheadFields(registry, letterhead)
        }
        // Header and footer elements render inside `rpdf-slot`s.
        const slots: ReactElement[] = []
        function slot(name: string, content: ReactNode): void {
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

function viewElement(
    props: ViewProps<ReactNode>,
    registry: RenderRegistry,
): ReactElement {
    if (
        props.bookmark === undefined &&
        props.marker === undefined &&
        props.start === undefined &&
        props.background === undefined
    ) {
        return rawElement1(
            registry,
            'rpdf-view',
            simpleBoxProps(props),
            props.children,
        )
    }
    const fields = withBackground(registry, view(props))
    return element1(registry, 'rpdf-view', fields, props.children)
}

/** The page's slot with a view, or empty: these pages have no header or footer. */
function regionComponent(
    name: 'Header' | 'Footer',
): (props: HeaderProps<ReactNode> | FooterProps<ReactNode>) => ReactElement {
    function Region(
        props: HeaderProps<ReactNode> | FooterProps<ReactNode>,
    ): ReactElement {
        const registry = useRenderRegistry(name)
        const variant = regionVariant(name, props.on)
        const region = name === 'Header' ? 'header' : 'footer'
        return React.createElement(
            'rpdf-slot',
            { name: variant === undefined ? region : `${variant}.${region}` },
            hasNoChildren(props.children) && props.background === undefined
                ? null
                : // The slot has no path of its own.
                  checked(name, props, viewElement(props, registry), registry),
        )
    }
    return markReactComponent(Region, name)
}

/**
 * A box at the top of every page of its `Page`, or with `on` of its first,
 * last, odd or even pages. It is a child of `Page`, also in a fragment or
 * as the root of an own component; its place among the other children does
 * not matter.
 */
export const Header: (props: HeaderProps<ReactNode>) => ReactElement =
    /*#__PURE__*/ regionComponent('Header')

/**
 * A box at the bottom of every page of its `Page`, for example with
 * `Page <PageNumber /> of <TotalPages />`; otherwise like `Header`.
 */
export const Footer: (props: FooterProps<ReactNode>) => ReactElement =
    /*#__PURE__*/ regionComponent('Footer')

/** A generic box: block, flex or grid container. */
export const View = /*#__PURE__*/ component<ViewProps<ReactNode>>(
    'View',
    viewElement,
)

/**
 * A list of `ListItem`s with bullets, or with numbers if it is `ordered`.
 * The markers get their room in front of the items; `className` can change
 * both, for example `list-[lower-alpha] ps-8 marker:text-sky-700`.
 */
export const List = /*#__PURE__*/ markReactComponent(function List(
    props: ListProps<ReactNode>,
): ReactElement {
    return React.createElement(
        View,
        listParts(props, React.Fragment),
        props.children,
    )
}, 'List')

/**
 * An item of a `List`: text, other elements, or both. Text between other
 * elements becomes a paragraph, which the engine makes, because only it
 * knows what the components in the item render.
 */
export const ListItem = /*#__PURE__*/ component<ListItemProps<ReactNode>>(
    'ListItem',
    ({ children, ...attributes }, registry) => {
        const fields = withBackground(registry, view(listItemParts(attributes)))
        const isInline = hasOwnText(children, React.Fragment)
        return element1(
            registry,
            'rpdf-list-item',
            isInline ? { ...fields, inline: true } : fields,
            children,
        )
    },
)

function textElement(
    props: TextProps<ReactNode>,
    registry: RenderRegistry,
    inText: boolean,
): ReactElement {
    if (inText) {
        return element1(
            registry,
            'rpdf-span',
            inlineTextFields(props, 'Text'),
            props.children,
        )
    }
    const content = needsInlineContext(props.children)
        ? React.createElement(
              InlineTextContext.Provider,
              { value: true },
              props.children,
          )
        : props.children
    if (props.bookmark === undefined && props.marker === undefined) {
        return rawElement1(
            registry,
            'rpdf-text',
            simpleBoxProps(props),
            content,
        )
    }
    return element1(registry, 'rpdf-text', text(props), content)
}

/** A paragraph of text, or an inline run inside a paragraph. */
export const Text = /*#__PURE__*/ component<TextProps<ReactNode>>(
    'Text',
    (props, registry) =>
        textElement(props, registry, React.useContext(InlineTextContext)),
)

/**
 * A raster image (PNG, JPEG, GIF, WebP) from bytes or a `data:` URL, sized
 * like an HTML `<img>` with Tailwind's preflight.
 */
export const Image = /*#__PURE__*/ component<ImageProps>(
    'Image',
    (props, registry) => {
        noChildren('Image', props)
        const { src, ...fields } = image(props)
        return element0(registry, 'rpdf-image', {
            ...fields,
            asset: registry.picture('image', src, invalid),
        })
    },
)

function drawing(
    registry: RenderRegistry,
    { src, ...fields }: SvgNodeInput,
): ReactElement {
    return element0(registry, 'rpdf-svg', {
        ...fields,
        asset: registry.picture('svg', src, invalid),
    })
}

/** An SVG drawn as vectors, from markup or `.svg` bytes; it sizes like an image. */
export const Svg = /*#__PURE__*/ component<SvgProps>(
    'Svg',
    (props, registry) => {
        noChildren('Svg', props)
        return drawing(registry, svg(props))
    },
)

/**
 * A QR code of a text, such as a link: the smallest one that holds it, drawn
 * as sharp shapes in the text color of `className`. Without a width, one
 * square measures 0.53 mm; keep at least 0.4 mm for phones.
 */
export const QrCode = /*#__PURE__*/ component<QrCodeProps>(
    'QrCode',
    (props, registry) => {
        noChildren('QrCode', props)
        return drawing(registry, svg(qrCodeParts(props)))
    },
)

function fieldElement(
    type: Field['type'],
    props: object,
    registry: RenderRegistry,
    // The engine explains that only a button has children.
    children = (props as { readonly children?: ReactNode }).children,
): ReactElement {
    return fieldNode<ReactNode, ReactElement>(
        type,
        props,
        {
            view: (attributes, nodes) =>
                element(registry, 'rpdf-view', view(attributes), ...nodes),
            text: (attributes, content) =>
                element1(registry, 'rpdf-text', text(attributes), content),
        },
        [children],
    )
}

/**
 * A text that the reader of the PDF can fill in, with several lines if it is
 * `multiline`. Its `label` is above it. `className` styles the box and the
 * text; without a width, the field fills its container like a `View`.
 */
export const TextField = /*#__PURE__*/ component<TextFieldProps>(
    'TextField',
    (props, registry) => fieldElement('text', props, registry),
)

/** A box that the reader of the PDF can tick, with its `label` beside it. */
export const CheckboxField = /*#__PURE__*/ component<CheckboxFieldProps>(
    'CheckboxField',
    (props, registry) => fieldElement('checkbox', props, registry),
)

/**
 * A group of `options`, of which one can be selected. `className` styles the
 * box around them: `flex-row gap-4` puts them side by side. Without `options`,
 * it is a single choice with its `value`; the choices of a group have the
 * same `name`.
 */
export const RadioField = /*#__PURE__*/ component<RadioFieldProps>(
    'RadioField',
    (props, registry) => fieldElement('radio', props, registry),
)

/** One of several `options` in a list that opens; `editable` allows other values. */
export const SelectField = /*#__PURE__*/ component<SelectFieldProps>(
    'SelectField',
    (props, registry) => fieldElement('select', props, registry),
)

/** A list that shows several `options` at once, of which one or, if `multiple`, more are selected. */
export const ListField = /*#__PURE__*/ component<ListFieldProps>(
    'ListField',
    (props, registry) => fieldElement('list', props, registry),
)

/**
 * A button that resets the form or sends its values to an address. It shows
 * its children, or its `label` without any.
 */
export const ButtonField = /*#__PURE__*/ component<ButtonFieldProps<ReactNode>>(
    'ButtonField',
    (props, registry) => {
        const children = isEmpty(props.children)
            ? React.createElement(Text, null, props.label)
            : props.children
        return fieldElement('button', props, registry, children)
    },
)

/** A clickable box, or a link that runs inline inside a paragraph. */
export const Link = /*#__PURE__*/ component<LinkProps<ReactNode>>(
    'Link',
    (props, registry) => {
        const inText = React.useContext(InlineTextContext)
        if (inText) {
            const fields = {
                ...inlineTextFields(props, 'Link'),
                href: linkDestination(props),
            }
            return element1(registry, 'rpdf-span', fields, props.children)
        }
        const fields = withBackground(registry, link(props))
        return element1(registry, 'rpdf-view', fields, props.children)
    },
)

/** An invisible link target: `<Anchor id="terms" />` is where `<Link href="#terms">` jumps. */
export const Anchor = /*#__PURE__*/ component<AnchorProps>(
    'Anchor',
    (props, registry) => {
        noChildren('Anchor', props)
        return element0(registry, 'rpdf-view', anchor(props))
    },
)

/** Starts the content that follows it on a new page (`break-after-page`). */
export const PageBreak = /*#__PURE__*/ component<PageBreakProps>(
    'PageBreak',
    (props, registry) => {
        noChildren('PageBreak', props)
        return element0(registry, 'rpdf-view', pageBreak())
    },
)

/**
 * Keeps its children together on one page when they fit on one: a box with
 * `break-inside-avoid`, plus `break-after-avoid` with `withNext`.
 */
export const Keep = /*#__PURE__*/ component<KeepProps<ReactNode>>(
    'Keep',
    (props, registry) =>
        element1(
            registry,
            'rpdf-view',
            withBackground(registry, keep(props)),
            props.children,
        ),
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
                    hasNoChildren(content)
                        ? React.createElement(Cell)
                        : content,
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
        return rawElement1(
            registry,
            'rpdf-row',
            rowProps(props, registry),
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
        return rawElement1(
            registry,
            'rpdf-cell',
            cellProps(props, column, registry),
            props.children,
        )
    },
)

/** The number of the page the text is on, inside a `Text`. */
export const PageNumber = /*#__PURE__*/ component<PageNumberProps>(
    'PageNumber',
    (props, registry) => {
        noChildren('PageNumber', props)
        return element0(registry, 'rpdf-page-number', pageNumber(props))
    },
)

/** The page number of a destination, inside a `Text`. */
export const PageReference = /*#__PURE__*/ component<PageReferenceProps>(
    'PageReference',
    (props, registry) => {
        noChildren('PageReference', props)
        return element0(registry, 'rpdf-page-reference', pageReference(props))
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
        return element0(registry, 'rpdf-total-pages', totalPages(props))
    },
)

/** The value of a running marker on the page, inside a `Text`. */
export const Marker = /*#__PURE__*/ component<MarkerProps>(
    'Marker',
    (props, registry) => {
        noChildren('Marker', props)
        return element0(registry, 'rpdf-marker', marker(props))
    },
)

/**
 * A comment for the reader of the PDF: an icon that opens a window with the
 * text. It takes no space. In a `Text` it is next to the text before it, and
 * as a child of a `Page`, a box or a `Cell` in the top right corner.
 */
export const Note = /*#__PURE__*/ component<NoteProps<ReactNode>>(
    'Note',
    (props, registry) =>
        element1(registry, 'rpdf-note', noteFields(props), props.children),
)
