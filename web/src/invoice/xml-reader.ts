// A namespace-aware reader of XML 1.0 without document types, written for
// untrusted invoices: no browser globals, no entities beyond the predefined
// ones, and limits on what the document may hold.
import type {
    XmlAttribute,
    XmlElement,
    XmlErrorReason,
    XmlLimits,
} from './Types/xml-reader.ts'

/** Why the reader refused its input, and where. */
export class XmlReadError extends Error {
    readonly reason: XmlErrorReason
    readonly line: number | undefined
    readonly column: number | undefined

    constructor(
        reason: XmlErrorReason,
        message: string,
        position?: { readonly line: number; readonly column: number },
    ) {
        super(message)
        this.name = 'XmlReadError'
        this.reason = reason
        this.line = position?.line
        this.column = position?.column
    }
}

const xmlNamespace = 'http://www.w3.org/XML/1998/namespace'
const xmlnsNamespace = 'http://www.w3.org/2000/xmlns/'

/** A character that XML 1.0 allows nowhere, a lone surrogate included. */
const invalidCharacter =
    /[^\t\n\r\u0020-\uD7FF\uE000-\uFFFD\u{10000}-\u{10FFFF}]/u
const nameStart =
    'A-Z_a-z\\u00C0-\\u00D6\\u00D8-\\u00F6\\u00F8-\\u02FF\\u0370-\\u037D\\u037F-\\u1FFF\\u200C\\u200D\\u2070-\\u218F\\u2C00-\\u2FEF\\u3001-\\uD7FF\\uF900-\\uFDCF\\uFDF0-\\uFFFD\\u{10000}-\\u{EFFFF}'
const ncName = `[${nameStart}][${nameStart}\\-.0-9\\u00B7\\u0300-\\u036F\\u203F\\u2040]*`
/** A local name with an optional prefix, as Namespaces in XML allows it. */
// eslint-disable-next-line no-misleading-character-class -- Names of XML may contain combining marks and joiners.
const qualifiedName = new RegExp(`${ncName}(?::${ncName})?`, 'uy')
const reference = new RegExp(
    // eslint-disable-next-line no-misleading-character-class -- As in qualifiedName.
    `&(?:#x([0-9A-Fa-f]+)|#([0-9]+)|(${ncName}));`,
    'uy',
)
const declaration =
    /<\?xml[ \t\r\n]+version[ \t\r\n]*=[ \t\r\n]*(["'])1\.[0-9]+\1(?:[ \t\r\n]+encoding[ \t\r\n]*=[ \t\r\n]*(["'])[A-Za-z][\w.-]*\2)?(?:[ \t\r\n]+standalone[ \t\r\n]*=[ \t\r\n]*(["'])(?:yes|no)\3)?[ \t\r\n]*\?>/y
const lineBreaks = /\r\n?/g
const attributeSpace = /\r\n|[\t\n\r]/g

const predefined: Readonly<Record<string, string>> = {
    lt: '<',
    gt: '>',
    amp: '&',
    apos: "'",
    quot: '"',
}

const isSpace = (code: number): boolean =>
    code === 0x20 || code === 0x09 || code === 0x0a || code === 0x0d

const isCharacter = (code: number): boolean =>
    code === 0x09 ||
    code === 0x0a ||
    code === 0x0d ||
    (code >= 0x20 && code <= 0xd7ff) ||
    (code >= 0xe000 && code <= 0xfffd) ||
    (code >= 0x10000 && code <= 0x10ffff)

type Writable<T> = { -readonly [Key in keyof T]: T[Key] }

interface OpenElement {
    readonly element: Writable<XmlElement>
    readonly scope: ReadonlyMap<string, string>
    /** Children per namespace and local name, for their positions. */
    counts: Map<string, number> | undefined
}

interface WrittenAttribute {
    readonly name: string
    readonly value: string
    readonly offset: number
}

const noAttributes: readonly XmlAttribute[] = Object.freeze([])
const noChildren: readonly XmlElement[] = Object.freeze([])
const noNamespaces: ReadonlyMap<string, string> = new Map()

class XmlParser {
    private readonly source: string
    private readonly limits: XmlLimits
    private index = 0
    private elements = 0
    private attributes = 0
    private readonly open: OpenElement[] = []
    private root: XmlElement | undefined
    // The line of `scanned`, for the positions of the elements in order.
    private scanned = 0
    private line = 1
    private lineStart = 0

    constructor(source: string, limits: XmlLimits) {
        this.source = source
        this.limits = limits
    }

    read(): XmlElement {
        const { source } = this
        const invalid = invalidCharacter.exec(source)
        if (invalid !== null)
            this.fail(
                invalid.index,
                `The character U+${source.codePointAt(invalid.index)!.toString(16).toUpperCase().padStart(4, '0')} is not allowed in XML`,
            )
        this.xmlDeclaration()
        this.misc()
        if (this.index >= source.length)
            this.fail(this.index, 'The document has no root element')
        if (!this.startsElement())
            this.fail(this.index, 'Expected the root element')
        this.content()
        this.misc()
        if (this.index < source.length)
            this.fail(this.index, 'Unexpected content after the root element')
        return this.root!
    }

    private fail(
        offset: number,
        message: string,
        reason: XmlErrorReason = 'syntax',
    ): never {
        throw new XmlReadError(reason, message, this.position(offset))
    }

    /** Line and column of `offset`; cheap for offsets in document order. */
    private position(offset: number) {
        const { source } = this
        if (offset < this.scanned) {
            this.scanned = 0
            this.line = 1
            this.lineStart = 0
        }
        for (let at = this.scanned; at < offset; at += 1) {
            const code = source.charCodeAt(at)
            if (
                code === 0x0a ||
                (code === 0x0d && source.charCodeAt(at + 1) !== 0x0a)
            ) {
                this.line += 1
                this.lineStart = at + 1
            }
        }
        this.scanned = offset
        return { line: this.line, column: offset - this.lineStart + 1 }
    }

    private skipSpace(): boolean {
        const start = this.index
        while (isSpace(this.source.charCodeAt(this.index))) this.index += 1
        return this.index > start
    }

    private name(at: number): string {
        qualifiedName.lastIndex = at
        const match = qualifiedName.exec(this.source)
        if (match === null) this.fail(at, 'Expected a name')
        this.index = at + match[0].length
        return match[0]
    }

    private startsElement(): boolean {
        const { source, index } = this
        if (source.charCodeAt(index) !== 0x3c) return false
        const next = source.charCodeAt(index + 1)
        return next !== 0x2f && next !== 0x21 && next !== 0x3f
    }

    private xmlDeclaration(): void {
        const { source } = this
        if (!source.startsWith('<?xml') || !/[\s?]/.test(source.charAt(5)))
            return
        declaration.lastIndex = 0
        const match = declaration.exec(source)
        if (match === null) this.fail(0, 'The XML declaration is not valid')
        this.index = match[0].length
    }

    /** Comments, processing instructions and white space around the root. */
    private misc(): void {
        const { source } = this
        for (;;) {
            this.skipSpace()
            if (source.startsWith('<!--', this.index)) this.comment()
            else if (source.startsWith('<?', this.index))
                this.processingInstruction()
            else if (source.startsWith('<!DOCTYPE', this.index))
                this.refuseDoctype()
            else return
        }
    }

    private refuseDoctype(): never {
        this.fail(
            this.index,
            'Document type declarations are not allowed',
            'doctype',
        )
    }

    private comment(): void {
        const start = this.index
        const end = this.source.indexOf('--', start + 4)
        if (end === -1)
            this.fail(this.source.length, 'The comment is not closed')
        if (this.source.charCodeAt(end + 2) !== 0x3e)
            this.fail(end, 'A comment must not contain --')
        this.index = end + 3
    }

    private processingInstruction(): void {
        const start = this.index
        const target = this.name(start + 2)
        if (target.toLowerCase() === 'xml')
            this.fail(start, 'The XML declaration must start the document')
        const end = this.source.indexOf('?>', this.index)
        if (end === -1)
            this.fail(
                this.source.length,
                'The processing instruction is not closed',
            )
        if (end > this.index && !this.skipSpace())
            this.fail(this.index, 'Expected white space after the target')
        this.index = end + 2
    }

    /** The root element and everything in it. */
    private content(): void {
        const { source, open } = this
        this.startTag()
        while (open.length > 0) {
            const tag = source.indexOf('<', this.index)
            const current = open.at(-1)!.element
            if (tag === -1)
                this.fail(
                    source.length,
                    `The element ${current.name} is not closed`,
                )
            if (tag > this.index)
                current.text += this.characterData(this.index, tag)
            this.index = tag
            if (source.startsWith('</', tag)) this.endTag()
            else if (source.startsWith('<!--', tag)) this.comment()
            else if (source.startsWith('<![CDATA[', tag)) {
                const end = source.indexOf(']]>', tag + 9)
                if (end === -1)
                    this.fail(source.length, 'The CDATA section is not closed')
                current.text += source
                    .slice(tag + 9, end)
                    .replace(lineBreaks, '\n')
                this.index = end + 3
            } else if (source.startsWith('<?', tag))
                this.processingInstruction()
            else if (source.startsWith('<!DOCTYPE', tag)) this.refuseDoctype()
            else if (source.startsWith('<!', tag))
                this.fail(tag, 'Unexpected markup declaration')
            else this.startTag()
        }
    }

    private startTag(): void {
        const { source } = this
        const start = this.index
        const name = this.name(start + 1)
        const written: WrittenAttribute[] = []
        let empty = false
        for (;;) {
            const spaced = this.skipSpace()
            const code = source.charCodeAt(this.index)
            if (code === 0x3e) {
                this.index += 1
                break
            }
            if (code === 0x2f && source.charCodeAt(this.index + 1) === 0x3e) {
                this.index += 2
                empty = true
                break
            }
            if (Number.isNaN(code))
                this.fail(
                    source.length,
                    `The start tag of ${name} is not closed`,
                )
            if (!spaced)
                this.fail(
                    this.index,
                    'Expected white space before an attribute',
                )
            written.push(this.attribute())
        }
        this.openElement(name, start, written, empty)
    }

    private attribute(): WrittenAttribute {
        const { source } = this
        const offset = this.index
        const name = this.name(offset)
        this.skipSpace()
        if (source.charCodeAt(this.index) !== 0x3d)
            this.fail(this.index, `Expected = after the attribute ${name}`)
        this.index += 1
        this.skipSpace()
        const quote = source.charAt(this.index)
        if (quote !== '"' && quote !== "'")
            this.fail(this.index, `Expected the quoted value of ${name}`)
        const end = source.indexOf(quote, this.index + 1)
        if (end === -1)
            this.fail(source.length, `The value of ${name} is not closed`)
        const written = source.slice(this.index + 1, end)
        const less = written.indexOf('<')
        if (less !== -1)
            this.fail(
                this.index + 1 + less,
                'An attribute value must not contain <',
            )
        const value = this.decode(written, this.index + 1, attributeSpace, ' ')
        this.index = end + 1
        return { name, value, offset }
    }

    private openElement(
        name: string,
        start: number,
        written: readonly WrittenAttribute[],
        empty: boolean,
    ): void {
        const { limits, open } = this
        const parent = open.at(-1)
        this.elements += 1
        if (this.elements > limits.maxElements)
            this.fail(
                start,
                `The document has more than ${limits.maxElements} elements`,
                'limit',
            )
        if (open.length + 1 > limits.maxDepth)
            this.fail(
                start,
                `The elements are nested deeper than ${limits.maxDepth} levels`,
                'limit',
            )
        this.attributes += written.length
        if (this.attributes > limits.maxAttributes)
            this.fail(
                start,
                `The document has more than ${limits.maxAttributes} attributes`,
                'limit',
            )
        const scope = this.scope(parent?.scope ?? noNamespaces, written)
        const [localName, namespace] = this.resolve(name, start, scope, false)
        const element: Writable<XmlElement> = {
            name,
            localName,
            namespace,
            attributes:
                written.length === 0
                    ? noAttributes
                    : this.resolveAttributes(written, scope),
            children: noChildren,
            text: '',
            parent: parent?.element,
            index: 1,
            ...this.position(start),
        }
        if (parent === undefined) this.root = element
        else {
            const key = `${namespace}\u0000${localName}`
            parent.counts ??= new Map()
            element.index = (parent.counts.get(key) ?? 0) + 1
            parent.counts.set(key, element.index)
            const siblings = parent.element.children
            if (siblings === noChildren) parent.element.children = [element]
            else (siblings as XmlElement[]).push(element)
        }
        if (!empty) open.push({ element, scope, counts: undefined })
    }

    private endTag(): void {
        const start = this.index
        const name = this.name(start + 2)
        this.skipSpace()
        if (this.source.charCodeAt(this.index) !== 0x3e)
            this.fail(this.index, `Expected > to close </${name}`)
        this.index += 1
        const current = this.open.pop()!.element
        if (current.name !== name)
            this.fail(
                start,
                `Expected </${current.name}> instead of </${name}>`,
            )
    }

    /** The namespace declarations of an element on top of its parent's. */
    private scope(
        inherited: ReadonlyMap<string, string>,
        written: readonly WrittenAttribute[],
    ): ReadonlyMap<string, string> {
        let scope: Map<string, string> | undefined
        for (const { name, value, offset } of written) {
            if (name !== 'xmlns' && !name.startsWith('xmlns:')) continue
            const prefix = name === 'xmlns' ? '' : name.slice(6)
            if (prefix === 'xmlns' || value === xmlnsNamespace)
                this.fail(offset, 'The xmlns namespace cannot be declared')
            if ((prefix === 'xml') !== (value === xmlNamespace))
                this.fail(
                    offset,
                    'The prefix xml belongs to the XML namespace only',
                )
            if (prefix !== '' && value === '')
                this.fail(offset, `The prefix ${prefix} cannot be undeclared`)
            scope ??= new Map(inherited)
            scope.set(prefix, value)
        }
        return scope ?? inherited
    }

    private resolve(
        name: string,
        offset: number,
        scope: ReadonlyMap<string, string>,
        attribute: boolean,
    ): readonly [localName: string, namespace: string] {
        const colon = name.indexOf(':')
        if (colon === -1)
            return [
                name,
                attribute
                    ? name === 'xmlns'
                        ? xmlnsNamespace
                        : ''
                    : (scope.get('') ?? ''),
            ]
        const prefix = name.slice(0, colon)
        const localName = name.slice(colon + 1)
        if (prefix === 'xml') return [localName, xmlNamespace]
        if (prefix === 'xmlns') {
            if (!attribute)
                this.fail(offset, 'An element cannot have the prefix xmlns')
            return [localName, xmlnsNamespace]
        }
        const namespace = scope.get(prefix)
        if (namespace === undefined)
            this.fail(offset, `The prefix ${prefix} is not declared`)
        return [localName, namespace]
    }

    private resolveAttributes(
        written: readonly WrittenAttribute[],
        scope: ReadonlyMap<string, string>,
    ): readonly XmlAttribute[] {
        const names = new Set<string>()
        const expanded = new Set<string>()
        return written.map(({ name, value, offset }) => {
            if (names.has(name))
                this.fail(offset, `The attribute ${name} is repeated`)
            names.add(name)
            const [localName, namespace] = this.resolve(
                name,
                offset,
                scope,
                true,
            )
            const key = `${namespace}\u0000${localName}`
            if (expanded.has(key))
                this.fail(offset, `The attribute ${name} is repeated`)
            expanded.add(key)
            return { name, localName, namespace, value }
        })
    }

    /** Text between two tags: references resolved, line breaks normalized. */
    private characterData(start: number, end: number): string {
        const written = this.source.slice(start, end)
        const cdataEnd = written.indexOf(']]>')
        if (cdataEnd !== -1)
            this.fail(start + cdataEnd, 'Text must not contain ]]>')
        return this.decode(written, start, lineBreaks, '\n')
    }

    /**
     * `written`, which starts at `offset`, with its references resolved. The
     * written characters that `space` matches become `replacement`.
     */
    private decode(
        written: string,
        offset: number,
        space: RegExp,
        replacement: string,
    ): string {
        let ampersand = written.indexOf('&')
        if (ampersand === -1) return written.replace(space, replacement)
        let decoded = ''
        let from = 0
        while (ampersand !== -1) {
            decoded += written
                .slice(from, ampersand)
                .replace(space, replacement)
            reference.lastIndex = ampersand
            const match = reference.exec(written)
            if (match === null)
                this.fail(offset + ampersand, 'Expected a reference after &')
            const [, hex, decimal, entity] = match
            if (entity !== undefined) {
                const character = predefined[entity]
                if (character === undefined)
                    this.fail(
                        offset + ampersand,
                        `The entity ${entity} is not declared`,
                    )
                decoded += character
            } else {
                const code = Number.parseInt(hex ?? decimal!, hex ? 16 : 10)
                if (!isCharacter(code))
                    this.fail(
                        offset + ampersand,
                        `The reference ${match[0]} is not a character of XML`,
                    )
                decoded += String.fromCodePoint(code)
            }
            from = reference.lastIndex
            ampersand = written.indexOf('&', from)
        }
        return decoded + written.slice(from).replace(space, replacement)
    }
}

/**
 * Reads an XML document from its text. Throws an `XmlReadError` for markup
 * that is not well-formed, a document type declaration or a broken limit;
 * the caller checks `maxInputBytes`.
 */
export function readXml(source: string, limits: XmlLimits): XmlElement {
    return new XmlParser(source, limits).read()
}

const runtime = globalThis as unknown as {
    /**
     * Takes any label of an encoding declaration and throws for one that it
     * does not know, whatever labels the type definitions of a runtime list.
     */
    readonly TextDecoder: new (
        label: string,
        options: { readonly fatal: boolean },
    ) => TextDecoder
}

/** The encoding of XML bytes: their byte order mark or declaration. */
function encodingOf(bytes: Uint8Array): string {
    const [first, second, third, fourth] = bytes
    if (first === 0xef && second === 0xbb && third === 0xbf) return 'utf-8'
    if (first === 0xfe && second === 0xff) return 'utf-16be'
    if (first === 0xff && second === 0xfe) return 'utf-16le'
    // `<?` in UTF-16 without a byte order mark.
    if (first === 0x00 && second === 0x3c && third === 0x00 && fourth === 0x3f)
        return 'utf-16be'
    if (first === 0x3c && second === 0x00 && third === 0x3f && fourth === 0x00)
        return 'utf-16le'
    const head = String.fromCharCode(...bytes.subarray(0, 256))
    const declared =
        /^<\?xml[ \t\r\n][^>]*?encoding[ \t\r\n]*=[ \t\r\n]*(["'])([A-Za-z][\w.-]*)\1/.exec(
            head,
        )?.[2]
    if (declared !== undefined && /^utf-?16/i.test(declared))
        throw new XmlReadError(
            'encoding',
            `The XML declares ${declared} but has no byte order mark of it`,
        )
    return declared ?? 'utf-8'
}

/**
 * Decodes XML bytes by their byte order mark or encoding declaration, in
 * UTF-8 without either. The runtime's `TextDecoder` knows the encodings
 * besides UTF-8 and UTF-16; bytes invalid in theirs are refused.
 */
export function decodeXml(bytes: Uint8Array): string {
    const encoding = encodingOf(bytes)
    let decoder: TextDecoder
    try {
        decoder = new runtime.TextDecoder(encoding, { fatal: true })
    } catch {
        throw new XmlReadError(
            'encoding',
            `The encoding ${encoding} is not supported`,
        )
    }
    try {
        return decoder.decode(bytes)
    } catch {
        throw new XmlReadError('encoding', `The XML is not valid ${encoding}`)
    }
}
