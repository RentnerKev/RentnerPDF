import { hostName } from '../components/host.ts'
import { InvoiceCheckContext } from '../components/invoice-check-context.ts'
import { InvoiceContext } from '../components/invoice-context.ts'
import type { DocumentProps } from '../components/Types/props.types.ts'
import { prepareInvoiceDocument } from '../invoice/document.ts'
import { useContext } from './context.ts'
import { sourceOf } from './source.ts'
import type {
    Component,
    Key,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './Types/element.types.ts'

const ELEMENT = Symbol.for('rentnerpdf.element')

/** Creates a lazy element; the JSX runtimes call this for every tag. */
export function createElement<P extends object>(
    type: Component<P>,
    props: P,
    source?: SourceLocation,
): PdfElement {
    const element =
        source === undefined
            ? { $$typeof: ELEMENT, type, props }
            : { $$typeof: ELEMENT, type, props, source }
    return 'eInvoice' in props &&
        props.eInvoice !== undefined &&
        hostName(type) === 'Document'
        ? withInvoice(element)
        : element
}

/** The props a JSX transform passes to the classic `createElement`. */
interface ClassicProps {
    readonly key?: unknown
    readonly __self?: unknown
    readonly __source?: SourceLocation
}

/**
 * React's classic `createElement(type, props, ...children)`, exported as
 * `createElement` from `@rentnerkev/pdf`. The automatic JSX transforms call
 * it instead of the runtime when a `key` follows a props spread
 * (`<Row {...row} key={row.id} />`). Like the runtime, it ignores the key;
 * children passed as arguments become `props.children`.
 */
export function createClassicElement<P extends object>(
    type: Component<P>,
    props: NoInfer<P> & { readonly key?: Key | null },
    ...children: PdfNode[]
): PdfElement {
    // Development transforms (Babel, Sucrase) add `__self` and `__source`.
    const {
        key: _key,
        __self: _self,
        __source: source,
        ...rest
    } = props as ClassicProps & Record<string, unknown>
    if (children.length > 0) {
        rest.children = children.length === 1 ? children[0] : children
    }
    return createElement(type, rest as P, source)
}

// Every invoice document has the type `EInvoiceDocument`: a new function per
// element would make equal documents differ for `sameDocument`, and `usePdf`
// would render again on every render.
let documentHost: PdfElement['type'] | undefined
// The element each invoice document's props belong to, for its JSX source.
const invoiceElements = new WeakMap<object, PdfElement>()

/** Provides invoice data to the existing host document when it renders. */
function withInvoice(host: PdfElement): PdfElement {
    documentHost = host.type
    const element: PdfElement = { ...host, type: EInvoiceDocument }
    invoiceElements.set(host.props, element)
    return element
}

/**
 * Renders the host document with its invoice data in context, once the
 * full validation of its XML has passed where the evaluation can wait.
 */
function EInvoiceDocument(
    props: DocumentProps<PdfNode>,
): PdfNode | Promise<PdfNode> {
    const element = invoiceElements.get(props)
    const host: PdfElement = {
        $$typeof: ELEMENT,
        // Set: only `withInvoice` creates elements of this type.
        type: documentHost as PdfElement['type'],
        props,
        source: element === undefined ? undefined : sourceOf(element),
    }
    const { children, eInvoice, ...attributes } = props
    if (eInvoice === undefined) return host
    const {
        attributes: prepared,
        presentation,
        validation,
    } = prepareInvoiceDocument(
        attributes,
        eInvoice,
        useContext(InvoiceCheckContext),
    )
    const document: PdfElement = {
        ...host,
        props: {
            ...prepared,
            children: createElement(InvoiceContext, {
                value: presentation,
                children,
            }),
        },
    }
    return validation === undefined ? document : validation.then(() => document)
}

/** Whether a value is an element created by JSX or `jsx()`. */
export function isElement(value: unknown): value is PdfElement {
    return (
        typeof value === 'object' &&
        value !== null &&
        '$$typeof' in value &&
        value.$$typeof === ELEMENT
    )
}

/** Groups children without adding a node (`<>…</>`). */
export function Fragment(props: { readonly children?: PdfNode }): PdfNode {
    return props.children
}
