import { hostName } from '../components/host.ts'
import { InvoiceContext } from '../components/invoice-context.ts'
import type { DocumentProps } from '../components/Types/props.ts'
import { prepareInvoiceDocument } from '../invoice/document.ts'
import { sourceOf } from './source.ts'
import type {
    Component,
    PdfElement,
    PdfNode,
    SourceLocation,
} from './Types/element.ts'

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

/** Provides invoice data to the existing host document when it renders. */
function withInvoice(host: PdfElement): PdfElement {
    const element: PdfElement = {
        ...host,
        type: function InvoiceDocument() {
            const { children, eInvoice, ...attributes } =
                host.props as DocumentProps<PdfNode>
            if (eInvoice === undefined) return host
            const { attributes: prepared, presentation } =
                prepareInvoiceDocument(attributes, eInvoice)
            return {
                ...host,
                source: sourceOf(element),
                props: {
                    ...prepared,
                    children: createElement(InvoiceContext, {
                        value: presentation,
                        children,
                    }),
                },
            }
        },
    }
    return element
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
