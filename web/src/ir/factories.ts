// Factories: the canonical IR builders. JSX elements are evaluated into
// these calls, and code without JSX can use them directly.
import type {
    DocumentAttributes,
    PageAttributes,
    TextAttributes,
    TextContent,
    ViewAttributes,
} from '../components/Types/props.ts'
import type {
    Document,
    Meta,
    Node,
    Page,
    TextNode,
    ViewNode,
} from './ir.generated.ts'
import { IR_VERSION } from './version.ts'

const meta = ({
    title,
    author,
    subject,
    keywords,
    lang,
}: DocumentAttributes): Meta | undefined => {
    const result: Meta = {}
    if (title !== undefined) result.title = title
    if (author !== undefined) result.author = author
    if (subject !== undefined) result.subject = subject
    if (keywords !== undefined) result.keywords = [...keywords]
    if (lang !== undefined) result.lang = lang
    return Object.keys(result).length === 0 ? undefined : result
}

/** Builds an IR document from metadata and pages. */
export function document(
    attributes: DocumentAttributes = {},
    pages: readonly Page[] = [],
): Document {
    const documentMeta = meta(attributes)
    return documentMeta === undefined
        ? { v: IR_VERSION, pages: [...pages] }
        : { v: IR_VERSION, meta: documentMeta, pages: [...pages] }
}

/** Builds a page from its attributes and its child nodes. */
export function page(
    attributes: PageAttributes = {},
    children: readonly Node[] = [],
): Page {
    const result: Page = {}
    if (attributes.size !== undefined) result.size = attributes.size
    if (attributes.orientation !== undefined) {
        result.orientation = attributes.orientation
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
    children: readonly Node[] = [],
): { t: 'view' } & ViewNode {
    const result: { t: 'view' } & ViewNode = { t: 'view' }
    if (attributes.className !== undefined) {
        result.className = attributes.className
    }
    if (attributes.style !== undefined) result.style = attributes.style
    if (attributes.role !== undefined) result.role = attributes.role
    if (attributes.lang !== undefined) result.lang = attributes.lang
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
    return result
}
