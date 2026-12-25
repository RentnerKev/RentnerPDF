// Writes core/src/invoice/validate/structure/{cii,ubl,words}.rs: compact,
// bit-packed tables of what the official XML schemas of electronic invoices
// allow, as far as it is reachable from the root elements: the elements of
// each complex type in order with their cardinality, the attributes of each
// value and the lexical data types of values and attributes. words.rs holds
// the words of the element names that both syntaxes share. The schemas are the CII
// D16B subset (UN/CEFACT) and UBL 2.1 Invoice and CreditNote (OASIS) of
// the pinned KoSIT XRechnung configuration, whose SHA-256 checksum is
// verified before use. Run with `--check` to compare.
//
//     bun scripts/generate-invoice-schemas.ts [--check] [--tools <dir>]
import { readFileSync, rmSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import { parseArgs } from 'node:util'
import {
    defaultToolsDirectory,
    verifiedTool,
    xrechnung,
} from './standards/tools.ts'
import { extractKositConfiguration } from './standards/validators.ts'
import { writeOrCheck } from './unicode-data-generator.ts'

const XSD = 'http://www.w3.org/2001/XMLSchema'

// --- A small XML reader for the schema files -------------------------------

interface XmlNode {
    readonly name: string
    readonly attributes: Readonly<Record<string, string>>
    readonly children: XmlNode[]
    /** The namespace bindings in scope by prefix, '' for the default. */
    readonly scope: ReadonlyMap<string, string>
}

interface XmlFile {
    readonly root: XmlNode
    readonly comments: readonly string[]
}

const entities: Readonly<Record<string, string>> = {
    lt: '<',
    gt: '>',
    amp: '&',
    quot: '"',
    apos: "'",
}

function decodeEntities(text: string, file: string): string {
    return text.replace(/&([^;]*);/g, (_, name: string) => {
        if (name.startsWith('#x'))
            return String.fromCodePoint(Number.parseInt(name.slice(2), 16))
        if (name.startsWith('#'))
            return String.fromCodePoint(Number.parseInt(name.slice(1), 10))
        const value = entities[name]
        if (value === undefined)
            throw new Error(`${file}: unknown entity &${name};`)
        return value
    })
}

/** The element tree and the comments of a schema file. */
function parseXml(text: string, file: string): XmlFile {
    const comments: string[] = []
    const open: XmlNode[] = []
    let root: XmlNode | undefined
    const startTag =
        /<([^\s/>]+)((?:\s+[^\s=/>]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(\/?)>/y
    const endTag = /<\/([^\s>]+)\s*>/y
    const attribute = /([^\s=]+)\s*=\s*(?:"([^"]*)"|'([^']*)')/g
    function skip(from: number, end: string) {
        const index = text.indexOf(end, from)
        if (index < 0) throw new Error(`${file}: unterminated markup`)
        return index
    }
    let index = 0
    while (true) {
        const lt = text.indexOf('<', index)
        if (lt < 0) break
        if (text.startsWith('<!--', lt)) {
            const end = skip(lt, '-->')
            comments.push(text.slice(lt + 4, end))
            index = end + 3
        } else if (text.startsWith('<?', lt)) {
            index = skip(lt, '?>') + 2
        } else if (text.startsWith('<![CDATA[', lt)) {
            index = skip(lt, ']]>') + 3
        } else if (text.startsWith('<!', lt)) {
            throw new Error(
                `${file}: document type declarations are not supported`,
            )
        } else if (text.startsWith('</', lt)) {
            endTag.lastIndex = lt
            const match = endTag.exec(text)
            const node = open.pop()
            if (match === null || node?.name !== match[1])
                throw new Error(`${file}: mismatched end tag at ${lt}`)
            index = endTag.lastIndex
        } else {
            startTag.lastIndex = lt
            const match = startTag.exec(text)
            if (match === null) throw new Error(`${file}: bad tag at ${lt}`)
            const parent = open.at(-1)
            const scope = new Map(parent?.scope)
            const attributes: Record<string, string> = {}
            for (const [, name, double, single] of match[2]!.matchAll(
                attribute,
            )) {
                const value = decodeEntities(double ?? single ?? '', file)
                if (name === 'xmlns') scope.set('', value)
                else if (name!.startsWith('xmlns:'))
                    scope.set(name!.slice(6), value)
                else attributes[name!] = value
            }
            const node: XmlNode = {
                name: match[1]!,
                attributes,
                children: [],
                scope,
            }
            if (parent === undefined) {
                if (root !== undefined) throw new Error(`${file}: two roots`)
                root = node
            } else {
                parent.children.push(node)
            }
            if (match[3] !== '/') open.push(node)
            index = startTag.lastIndex
        }
    }
    if (root === undefined || open.length > 0)
        throw new Error(`${file}: incomplete XML`)
    return { root, comments }
}

/** The expanded name `{namespace}local` of a qualified name in `node`. */
function expand(node: XmlNode, qualified: string): string {
    const colon = qualified.indexOf(':')
    const prefix = colon < 0 ? '' : qualified.slice(0, colon)
    const namespace = node.scope.get(prefix)
    if (namespace === undefined && prefix !== '')
        throw new Error(`Undeclared prefix in ${qualified}`)
    return `{${namespace ?? ''}}${qualified.slice(colon + 1)}`
}

/** The namespace and local name of an XML node, which must be in XSD. */
function xsdName(node: XmlNode): string {
    const name = expand(node, node.name)
    if (!name.startsWith(`{${XSD}}`))
        throw new Error(`Unexpected element ${node.name} in a schema`)
    return name.slice(XSD.length + 2)
}

function xsdChildren(node: XmlNode) {
    return node.children.filter((child) => xsdName(child) !== 'annotation')
}

// --- The schema documents ---------------------------------------------------

interface Definition {
    readonly node: XmlNode
    readonly namespace: string
}

type DefinitionKind = 'element' | 'complexType' | 'simpleType'

/**
 * The schema files of a document type. Imported files are read when a
 * reference needs their namespace, so the files that only document
 * extensions (such as the signatures) stay out.
 */
class SchemaSet {
    /** Paths relative to the configuration, in the order they were read. */
    readonly files: string[] = []
    readonly comments = new Map<string, readonly string[]>()
    private readonly definitions = new Map<string, Definition>()
    private readonly imports = new Map<string, string>()

    constructor(
        private readonly configuration: string,
        roots: readonly string[],
    ) {
        for (const root of roots) this.read(join(configuration, root))
    }

    /** The definition of `kind` with the expanded name `key`, if any. */
    find(kind: DefinitionKind, key: string): Definition | undefined {
        const namespace = key.slice(1, key.indexOf('}'))
        const pending = this.imports.get(namespace)
        if (pending !== undefined) {
            this.imports.delete(namespace)
            this.read(pending)
        }
        return this.definitions.get(`${kind} ${key}`)
    }

    private read(path: string): void {
        const file = relative(this.configuration, path).replaceAll('\\', '/')
        if (this.files.includes(file)) return
        this.files.push(file)
        const { root, comments } = parseXml(readFileSync(path, 'utf8'), file)
        this.comments.set(file, comments)
        if (xsdName(root) !== 'schema') throw new Error(`${file}: no schema`)
        const namespace = root.attributes.targetNamespace ?? ''
        if (root.attributes.elementFormDefault !== 'qualified')
            throw new Error(`${file}: elements must be qualified`)
        if (
            (root.attributes.attributeFormDefault ?? 'unqualified') !==
            'unqualified'
        )
            throw new Error(`${file}: attributes must be unqualified`)
        for (const child of xsdChildren(root)) {
            const kind = xsdName(child)
            const location = resolve(
                dirname(path),
                child.attributes.schemaLocation ?? '',
            )
            if (kind === 'include') {
                this.read(location)
            } else if (kind === 'import') {
                const imported = child.attributes.namespace!
                if (
                    !this.files.some(
                        (known) =>
                            resolve(this.configuration, known) === location,
                    )
                )
                    this.imports.set(imported, location)
            } else if (
                kind === 'element' ||
                kind === 'complexType' ||
                kind === 'simpleType'
            ) {
                const key = `${kind} {${namespace}}${child.attributes.name}`
                if (this.definitions.has(key))
                    throw new Error(`${file}: ${key} twice`)
                this.definitions.set(key, { node: child, namespace })
            } else {
                throw new Error(`${file}: unsupported ${kind}`)
            }
        }
    }
}

// --- The resolved content models --------------------------------------------

/**
 * The lexical checks of a simple value. The string types and anyURI are
 * not checked: every string that XML allows is a valid xs:string,
 * xs:normalizedString or xs:token, and Xerces accepts almost every string as
 * an anyURI.
 */
type Lexical =
    | 'Text'
    | 'Decimal'
    | 'Date'
    | 'DateTime'
    | 'Time'
    | 'Boolean'
    | 'Base64'
    | 'Language'
    | 'Code3'

const builtins: Readonly<Record<string, Lexical>> = {
    string: 'Text',
    normalizedString: 'Text',
    token: 'Text',
    anyURI: 'Text',
    decimal: 'Decimal',
    date: 'Date',
    dateTime: 'DateTime',
    time: 'Time',
    boolean: 'Boolean',
    base64Binary: 'Base64',
    language: 'Language',
}

/** The built-in types whose values collapse their white space. */
const collapsing = new Set([
    'token',
    'language',
    'decimal',
    'date',
    'dateTime',
    'time',
    'boolean',
    'base64Binary',
    'anyURI',
])

interface SimpleValue {
    readonly lexical: Lexical
    /** The built-in type that the value derives from. */
    readonly builtin: string
}

interface Attribute {
    readonly name: string
    readonly value: SimpleValue
    readonly required: boolean
    readonly fixed?: string
}

interface Declaration {
    readonly namespace: string
    readonly name: string
    readonly type: string
}

interface Particle {
    readonly element: Declaration
    readonly min: 0 | 1
    readonly unbounded: boolean
}

type Content =
    | { readonly kind: 'sequence' | 'choice'; readonly particles: Particle[] }
    | { readonly kind: 'any' }
    | {
          readonly kind: 'simple'
          readonly value: SimpleValue
          readonly attributes: Attribute[]
      }

class Resolver {
    readonly types = new Map<string, Content>()

    constructor(private readonly set: SchemaSet) {}

    /** The value of a built-in or simple type with its facets. */
    simpleValue(key: string): SimpleValue {
        if (key.startsWith(`{${XSD}}`)) {
            const builtin = key.slice(XSD.length + 2)
            const lexical = builtins[builtin]
            if (lexical === undefined)
                throw new Error(`Unsupported built-in type ${builtin}`)
            return { lexical, builtin }
        }
        const definition = this.set.find('simpleType', key)
        if (definition === undefined)
            throw new Error(`Unknown simple type ${key}`)
        return this.restriction(definition.node)
    }

    /** The value of a simpleType node: a restriction with known facets. */
    private restriction(simpleType: XmlNode): SimpleValue {
        const [restriction, ...rest] = xsdChildren(simpleType)
        if (
            restriction === undefined ||
            rest.length > 0 ||
            xsdName(restriction) !== 'restriction'
        )
            throw new Error('Only restrictions of simple types are supported')
        const base = this.simpleValue(
            expand(restriction, restriction.attributes.base!),
        )
        const facets = Object.fromEntries(
            xsdChildren(restriction).map((facet) => [
                xsdName(facet),
                facet.attributes.value,
            ]),
        )
        const names = Object.keys(facets).toSorted().join()
        if (names === '') return base
        if (
            names === 'maxLength,minLength' &&
            facets.minLength === '1' &&
            facets.maxLength === '3' &&
            base.builtin === 'token'
        )
            return { lexical: 'Code3', builtin: base.builtin }
        throw new Error(`Unsupported facets ${names}`)
    }

    private attribute(node: XmlNode): Attribute {
        const { name, type, use = 'optional', fixed, ...rest } = node.attributes
        if (
            name === undefined ||
            type === undefined ||
            Object.keys(rest).length > 0
        )
            throw new Error(
                `Unsupported attribute declaration ${JSON.stringify(node.attributes)}`,
            )
        if (use !== 'optional' && use !== 'required')
            throw new Error(`Unsupported attribute use ${use}`)
        const value = this.simpleValue(expand(node, type))
        if (fixed !== undefined && !collapsing.has(value.builtin))
            throw new Error(
                `Fixed value of ${name} without collapsed white space`,
            )
        return { name, value, required: use === 'required', fixed }
    }

    /** The content of a named type, resolved once. */
    complexType(key: string): Content {
        const known = this.types.get(key)
        if (known !== undefined) return known
        const definition = this.set.find('complexType', key)
        const content: Content =
            definition === undefined
                ? {
                      kind: 'simple',
                      value: this.simpleValue(key),
                      attributes: [],
                  }
                : this.content(definition.node, definition.namespace)
        this.types.set(key, content)
        return content
    }

    /** The content of a complexType node in the schema of `namespace`. */
    content(complexType: XmlNode, namespace: string): Content {
        const { name: _, ...attributes } = complexType.attributes
        if (Object.keys(attributes).length > 0)
            throw new Error(
                `Unsupported complex type ${JSON.stringify(attributes)}`,
            )
        const [model, ...rest] = xsdChildren(complexType)
        if (model === undefined || rest.length > 0)
            throw new Error('Complex types need exactly one content model')
        const kind = xsdName(model)
        if (kind === 'simpleContent') return this.simpleContent(model)
        if (kind !== 'sequence' && kind !== 'choice')
            throw new Error(`Unsupported content model ${kind}`)
        if (Object.keys(model.attributes).length > 0)
            throw new Error('Groups with occurrences are not supported')
        const children = xsdChildren(model)
        if (children.length === 1 && xsdName(children[0]!) === 'any') {
            const any = children[0]!.attributes
            if (
                kind !== 'sequence' ||
                any.namespace !== '##other' ||
                (any.minOccurs ?? '1') !== '1' ||
                (any.maxOccurs ?? '1') !== '1'
            )
                throw new Error(`Unsupported wildcard ${JSON.stringify(any)}`)
            return { kind: 'any' }
        }
        const particles = children.map((child) =>
            this.particle(child, namespace),
        )
        if (
            kind === 'choice' &&
            particles.some((p) => p.min !== 1 || p.unbounded)
        )
            throw new Error('Choices need single required elements')
        // The walker tells elements of a content model apart by their local
        // names and keeps a bit per particle.
        const names = new Set(particles.map((p) => p.element.name))
        if (names.size !== particles.length)
            throw new Error('A local name occurs twice in one content model')
        if (particles.length > 128)
            throw new Error('More than 128 particles in a type')
        return { kind, particles }
    }

    private particle(node: XmlNode, namespace: string): Particle {
        if (xsdName(node) !== 'element')
            throw new Error(`Unsupported particle ${node.name}`)
        const {
            name,
            ref,
            type,
            minOccurs = '1',
            maxOccurs = '1',
            ...rest
        } = node.attributes
        if (Object.keys(rest).length > 0)
            throw new Error(
                `Unsupported element ${JSON.stringify(node.attributes)}`,
            )
        if (minOccurs !== '0' && minOccurs !== '1')
            throw new Error(`Unsupported minOccurs ${minOccurs}`)
        if (maxOccurs !== '1' && maxOccurs !== 'unbounded')
            throw new Error(`Unsupported maxOccurs ${maxOccurs}`)
        let element: Declaration
        if (ref !== undefined) {
            const key = expand(node, ref)
            const global = this.set.find('element', key)
            if (global === undefined) throw new Error(`Unknown element ${key}`)
            element = this.declaration(global.node, global.namespace)
        } else {
            if (name === undefined) throw new Error('An element without a name')
            element = this.declaration(node, namespace, type)
        }
        return {
            element,
            min: minOccurs === '0' ? 0 : 1,
            unbounded: maxOccurs === 'unbounded',
        }
    }

    /** The declaration of an element node; anonymous types get a key of their own. */
    declaration(
        node: XmlNode,
        namespace: string,
        type = node.attributes.type,
    ): Declaration {
        const name = node.attributes.name!
        if (type !== undefined) {
            if (xsdChildren(node).length > 0)
                throw new Error(`${name} has a type and an inline type`)
            return { namespace, name, type: expand(node, type) }
        }
        const [inline, ...rest] = xsdChildren(node)
        if (
            inline === undefined ||
            rest.length > 0 ||
            xsdName(inline) !== 'complexType'
        )
            throw new Error(`${name} needs a type`)
        const key = `anonymous {${namespace}}${name} ${this.types.size}`
        this.types.set(key, this.content(inline, namespace))
        return { namespace, name, type: key }
    }

    private simpleContent(model: XmlNode): Content {
        const [derivation, ...rest] = xsdChildren(model)
        if (derivation === undefined || rest.length > 0)
            throw new Error('simpleContent needs one derivation')
        const kind = xsdName(derivation)
        const base = expand(derivation, derivation.attributes.base!)
        const own = xsdChildren(derivation).map((child) => {
            if (xsdName(child) !== 'attribute')
                throw new Error(`Unsupported ${child.name} in simpleContent`)
            return this.attribute(child)
        })
        if (kind === 'extension') {
            if (this.set.find('complexType', base) !== undefined) {
                const inherited = this.complexType(base)
                if (inherited.kind !== 'simple')
                    throw new Error(`${base} has no simple content`)
                const names = new Set(inherited.attributes.map((a) => a.name))
                if (own.some((a) => names.has(a.name)))
                    throw new Error('An extension declares an attribute again')
                return {
                    kind: 'simple',
                    value: inherited.value,
                    attributes: [...inherited.attributes, ...own],
                }
            }
            return {
                kind: 'simple',
                value: this.simpleValue(base),
                attributes: own,
            }
        }
        if (kind !== 'restriction')
            throw new Error(`Unsupported derivation ${kind}`)
        const inherited = this.complexType(base)
        if (inherited.kind !== 'simple')
            throw new Error(`${base} has no simple content`)
        const attributes = inherited.attributes.map(
            (attribute) =>
                own.find((a) => a.name === attribute.name) ?? attribute,
        )
        if (
            own.some(
                (a) => !inherited.attributes.some((b) => b.name === a.name),
            )
        )
            throw new Error('A restriction adds an attribute')
        return { kind: 'simple', value: inherited.value, attributes }
    }
}

// --- The tables --------------------------------------------------------------

interface Syntax {
    /** The module under core/src/invoice/validate/structure/. */
    readonly module: string
    readonly title: string
    /** The schema files of the root elements. */
    readonly files: readonly string[]
    /** The name of the constant of each root element's type, and the element. */
    readonly roots: readonly (readonly [constant: string, element: string])[]
    /** The prefix of each namespace for messages, in the order of the tags. */
    readonly namespaces: readonly (readonly [prefix: string, uri: string])[]
}

const syntaxes: readonly Syntax[] = [
    {
        module: 'cii',
        title: 'CII D16B (the subset of the XRechnung configuration)',
        files: ['resources/cii/16b/xsd/CrossIndustryInvoice_100pD16B.xsd'],
        roots: [
            [
                'ROOT',
                '{urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100}CrossIndustryInvoice',
            ],
        ],
        namespaces: [
            [
                'rsm',
                'urn:un:unece:uncefact:data:standard:CrossIndustryInvoice:100',
            ],
            [
                'ram',
                'urn:un:unece:uncefact:data:standard:ReusableAggregateBusinessInformationEntity:100',
            ],
            [
                'udt',
                'urn:un:unece:uncefact:data:standard:UnqualifiedDataType:100',
            ],
            [
                'qdt',
                'urn:un:unece:uncefact:data:standard:QualifiedDataType:100',
            ],
        ],
    },
    {
        module: 'ubl',
        title: 'UBL 2.1 Invoice and CreditNote',
        files: [
            'resources/ubl/2.1/xsd/maindoc/UBL-Invoice-2.1.xsd',
            'resources/ubl/2.1/xsd/maindoc/UBL-CreditNote-2.1.xsd',
        ],
        roots: [
            [
                'INVOICE',
                '{urn:oasis:names:specification:ubl:schema:xsd:Invoice-2}Invoice',
            ],
            [
                'CREDIT_NOTE',
                '{urn:oasis:names:specification:ubl:schema:xsd:CreditNote-2}CreditNote',
            ],
        ],
        namespaces: [
            [
                'cac',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonAggregateComponents-2',
            ],
            [
                'cbc',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonBasicComponents-2',
            ],
            [
                'ext',
                'urn:oasis:names:specification:ubl:schema:xsd:CommonExtensionComponents-2',
            ],
        ],
    },
]

/**
 * The characters of the words in lower case, as 5-bit symbols. A word starts
 * with an upper-case letter or is all upper case, such as `ID`.
 */
const ALPHABET = 'abcdefghijklmnopqrstuvwxyz0123'

/** The longest element name that the Rust side can decode. */
const MAX_NAME = 64

/** The bits that numbers below `count` need. */
function bitsFor(count: number) {
    return Math.max(1, Math.ceil(Math.log2(count)))
}

/**
 * Numbers of `width` bits as a little-endian bit stream, with two bytes of
 * padding so that every number can be read as three bytes.
 */
function pack(values: readonly number[], width: number): number[] {
    const bytes = Array.from(
        { length: Math.ceil((values.length * width) / 8) + 2 },
        () => 0,
    )
    values.forEach((value, index) => {
        if (!Number.isInteger(value) || value < 0 || value >= 2 ** width)
            throw new Error(`${value} does not fit ${width} bits`)
        for (let bit = 0; bit < width; bit++)
            if ((value >> bit) & 1) {
                const position = index * width + bit
                bytes[position >> 3]! |= 1 << (position & 7)
            }
    })
    return bytes
}

/** The CamelCase words of an element name, which concatenate to it. */
function splitWords(name: string): string[] {
    const words = name.match(/[A-Z][a-z]+|[A-Z]+(?![a-z])|[a-z]+|\d+/g) ?? []
    if (words.join('') !== name)
        throw new Error(`Cannot split ${name} into words`)
    return words
}

function compare(a: string, b: string) {
    return a < b ? -1 : a > b ? 1 : 0
}

interface ElementEntry {
    readonly namespace: number
    readonly name: string
    readonly words: readonly string[]
    readonly type: number
    index: number
}

interface Tables {
    readonly syntax: Syntax
    readonly set: SchemaSet
    readonly roots: readonly (readonly [constant: string, type: number])[]
    readonly types: readonly string[]
    readonly elements: readonly ElementEntry[]
    readonly elementBits: number
    readonly particles: readonly number[]
    readonly attributes: readonly string[]
    readonly attributeNames: readonly string[]
    readonly fixed: readonly string[]
}

/** The key of a simple type in the tables: its value and its attributes. */
function simpleSignature(content: Content & { kind: 'simple' }) {
    return JSON.stringify([
        content.value.lexical,
        content.attributes.map((a) => [
            a.name,
            a.value.lexical,
            a.required,
            a.fixed ?? '',
        ]),
    ])
}

/** The types reachable from the roots, the complex ones first, and their elements. */
function buildTables(workspace: string, syntax: Syntax): Tables {
    const set = new SchemaSet(workspace, syntax.files)
    const resolver = new Resolver(set)
    const rootTypes = syntax.roots.map(([constant, element]) => {
        const global = set.find('element', element)
        if (global === undefined) throw new Error(`Unknown root ${element}`)
        return [
            constant,
            resolver.declaration(global.node, global.namespace).type,
        ] as const
    })
    const reached = new Set<string>()
    const queue = rootTypes.map(([, type]) => type)
    while (queue.length > 0) {
        const key = queue.shift()!
        if (reached.has(key)) continue
        reached.add(key)
        const content = resolver.complexType(key)
        if (content.kind === 'sequence' || content.kind === 'choice')
            queue.push(
                ...content.particles.map((particle) => particle.element.type),
            )
    }
    const order = [...reached]
    const complex = order.filter(
        (key) => resolver.complexType(key).kind !== 'simple',
    )
    const typeIndex = new Map(complex.map((key, index) => [key, index]))
    const signatures: string[] = []
    for (const key of order) {
        const content = resolver.complexType(key)
        if (content.kind !== 'simple') continue
        const signature = simpleSignature(content)
        if (!signatures.includes(signature)) signatures.push(signature)
        typeIndex.set(key, complex.length + signatures.indexOf(signature))
    }
    if (complex.length + signatures.length > 256)
        throw new Error(`${syntax.module}: more than 256 types`)

    function namespaceTag(uri: string) {
        const tag = syntax.namespaces.findIndex(([, known]) => known === uri)
        if (tag < 0) throw new Error(`${syntax.module}: no prefix for ${uri}`)
        return tag
    }
    const entries = new Map<string, ElementEntry>()
    function entryOf({ element }: Particle) {
        const type = typeIndex.get(element.type)!
        const key = `{${element.namespace}}${element.name} ${type}`
        let entry = entries.get(key)
        if (entry === undefined) {
            entry = {
                namespace: namespaceTag(element.namespace),
                name: element.name,
                words: splitWords(element.name),
                type,
                index: 0,
            }
            entries.set(key, entry)
        }
        return entry
    }
    for (const key of complex) {
        const content = resolver.complexType(key)
        if (content.kind === 'sequence' || content.kind === 'choice')
            content.particles.forEach(entryOf)
    }
    // Elements with the same namespace and number of words form a group, so
    // the position of a name follows from its index.
    const elements = [...entries.values()].toSorted(
        (a, b) =>
            a.namespace - b.namespace ||
            a.words.length - b.words.length ||
            compare(a.name, b.name) ||
            a.type - b.type,
    )
    elements.forEach((entry, index) => {
        entry.index = index
    })
    // A particle is the index of its element and two bits: required and
    // unbounded.
    const elementBits = bitsFor(elements.length)
    if (elementBits > 14) throw new Error(`${syntax.module}: too many elements`)
    const long = elements.find((entry) => entry.name.length > MAX_NAME)
    if (long !== undefined)
        throw new Error(`${syntax.module}: ${long.name} is too long`)

    const types: string[] = []
    const particles: number[] = []
    for (const key of complex) {
        const content = resolver.complexType(key)
        if (content.kind === 'any') {
            types.push('Type { model: Model::Any, len: 0, start: 0 }')
            continue
        }
        if (content.kind === 'simple') throw new Error('unreachable')
        const start = particles.length
        for (const particle of content.particles)
            particles.push(
                entryOf(particle).index +
                    (particle.min === 1 ? 2 ** elementBits : 0) +
                    (particle.unbounded ? 2 ** (elementBits + 1) : 0),
            )
        if (start > 0xffff || content.particles.length > 0xff)
            throw new Error(`${syntax.module}: too many particles`)
        const model = content.kind === 'sequence' ? 'Sequence' : 'Choice'
        types.push(
            `Type { model: Model::${model}, len: ${content.particles.length}, start: ${start} }`,
        )
    }

    const simple = signatures.map(
        (signature) =>
            JSON.parse(signature) as [
                Lexical,
                [string, Lexical, boolean, string][],
            ],
    )
    const attributeNames = [
        ...new Set(simple.flatMap(([, list]) => list.map(([name]) => name))),
    ].toSorted(compare)
    const fixed = [
        ...new Set(
            simple.flatMap(([, list]) =>
                list.flatMap(([, , , value]) => (value ? [value] : [])),
            ),
        ),
    ].toSorted(compare)
    for (const value of fixed)
        if (!/^[\x20-\x7e]*$/.test(value) || /["\\]/.test(value))
            throw new Error(`Unsupported fixed value ${value}`)
    if (attributeNames.length > 0xff || fixed.length >= 0xff)
        throw new Error(
            `${syntax.module}: too many attribute names or fixed values`,
        )
    const attributes: string[] = []
    const lists = new Map<string, number>()
    for (const [lexical, list] of simple) {
        const key = JSON.stringify(list)
        let start = lists.get(key)
        if (start === undefined) {
            start = attributes.length
            lists.set(key, start)
            for (const [name, value, required, fixedValue] of list)
                attributes.push(
                    `Attribute { name: ${attributeNames.indexOf(name)}, lexical: Lexical::${value}, required: ${required}, fixed: ${fixedValue ? fixed.indexOf(fixedValue) + 1 : 0} }`,
                )
        }
        types.push(
            `Type { model: Model::Simple(Lexical::${lexical}), len: ${list.length}, start: ${start} }`,
        )
    }
    return {
        syntax,
        set,
        roots: rootTypes.map(
            ([constant, type]) => [constant, typeIndex.get(type)!] as const,
        ),
        types,
        elements,
        elementBits,
        particles,
        attributes,
        attributeNames,
        fixed,
    }
}

// --- The Rust files ----------------------------------------------------------

/** Words of `text` as comment lines of at most 79 characters. */
function wrapComment(text: string): string[] {
    const lines: string[] = []
    let line = '//'
    for (const word of text.split(/\s+/).filter(Boolean)) {
        if (line.length + 1 + word.length > 79 && line !== '//') {
            lines.push(line)
            line = '//'
        }
        line += ` ${word}`
    }
    lines.push(line)
    return lines
}

/** Items of an array as lines at most 100 characters wide. */
function itemLines(items: readonly string[], indent = 4): string {
    const lines: string[] = []
    const start = ' '.repeat(indent - 1)
    let line = start
    for (const value of items) {
        const item = ` ${value},`
        if (line.length + item.length > 100 && line !== start) {
            lines.push(line)
            line = start
        }
        line += item
    }
    if (line !== start) lines.push(line)
    return lines.join('\n')
}

function numberLines(values: readonly number[]) {
    return itemLines(values.map(String))
}

const PERMISSION = 'This document and translations of it may be copied'

/** The copyright and permission notices of the schema files, by notice. */
function notices(set: SchemaSet): string[] {
    const groups = new Map<string, string[]>()
    for (const file of set.files) {
        const comments = set.comments.get(file)!
        const copyright = /Copyright[^\n]*?All Rights Reserved\./i.exec(
            comments.join('\n'),
        )?.[0]
        const comment = comments.find((text) => text.includes(PERMISSION))
        if (copyright === undefined || comment === undefined)
            throw new Error(`${file}: no copyright or permission notice`)
        const notice = `${copyright}\n${comment.slice(comment.indexOf(PERMISSION)).replace(/\s+/g, ' ').trim()}`
        groups.set(notice, [...(groups.get(notice) ?? []), file])
    }
    const lines: string[] = []
    for (const [notice, files] of groups) {
        const [copyright, permission] = notice.split('\n') as [string, string]
        lines.push('//')
        for (const file of files) lines.push(`// ${file}`)
        lines.push(`// ${copyright}`, '//', ...wrapComment(permission))
    }
    return lines
}

/** A Rust slice of string literals. */
function rustStrings(values: readonly string[]): string {
    if (values.length === 0) return '[]'
    return `[\n${itemLines(
        values.map((value) => `"${value}"`),
        8,
    )}\n    ]`
}

function rustModule(
    tables: Tables,
    wordIndex: ReadonlyMap<string, number>,
    wordBits: number,
): string {
    const { syntax, elements } = tables
    const groups: string[] = []
    const names: number[] = []
    let previous = ''
    for (const entry of elements) {
        const group = `${entry.namespace} ${entry.words.length}`
        if (group !== previous) {
            groups.push(
                `    Group { first: ${entry.index}, words_start: ${names.length}, words: ${entry.words.length}, namespace: ${entry.namespace} },`,
            )
            previous = group
        }
        names.push(...entry.words.map((word) => wordIndex.get(word)!))
    }
    if (names.length > 0xffff)
        throw new Error(`${syntax.module}: names too long`)
    const about = `The structure of ${syntax.title}, derived from these XML schemas of the KoSIT XRechnung configuration ${xrechnung.version}. See also THIRD_PARTY_NOTICES.md.`
    return `// Generated by scripts/generate-invoice-schemas.ts. Do not edit.
//
${wrapComment(about).join('\n')}
${notices(tables.set).join('\n')}

use super::schema::{Attribute, Group, Lexical, Model, Schema, Type};

${tables.roots.map(([constant, type]) => `pub(super) const ${constant}: u8 = ${type};`).join('\n')}

#[rustfmt::skip]
pub(super) static SCHEMA: Schema = Schema {
    namespaces: &[
${syntax.namespaces.map(([prefix, uri]) => `        ("${prefix}", "${uri}"),`).join('\n')}
    ],
    groups: &GROUPS,
    names: &NAMES,
    element_types: &ELEMENT_TYPES,
    element_bits: ${tables.elementBits},
    particles: &PARTICLES,
    types: &TYPES,
    attributes: &ATTRIBUTES,
    attribute_names: &${rustStrings(tables.attributeNames)},
    fixed: &${rustStrings(tables.fixed)},
};

#[rustfmt::skip]
static GROUPS: [Group; ${groups.length}] = [
${groups.join('\n')}
];

/// The words of the names as ${wordBits}-bit indices.
#[rustfmt::skip]
static NAMES: [u8; ${pack(names, wordBits).length}] = [
${numberLines(pack(names, wordBits))}
];

#[rustfmt::skip]
static ELEMENT_TYPES: [u8; ${elements.length}] = [
${numberLines(elements.map((entry) => entry.type))}
];

/// ${tables.particles.length} particles of ${tables.elementBits + 2} bits.
#[rustfmt::skip]
static PARTICLES: [u8; ${pack(tables.particles, tables.elementBits + 2).length}] = [
${numberLines(pack(tables.particles, tables.elementBits + 2))}
];

#[rustfmt::skip]
static TYPES: [Type; ${tables.types.length}] = [
${tables.types.map((type) => `    ${type},`).join('\n')}
];

#[rustfmt::skip]
static ATTRIBUTES: [Attribute; ${tables.attributes.length}] = [
${tables.attributes.map((attribute) => `    ${attribute},`).join('\n')}
];
`
}

/** The shared words of the element names, grouped by length. */
function wordsModule(words: readonly string[], wordBits: number): string {
    const counts: number[] = []
    for (const word of words)
        counts[word.length - 1] = (counts[word.length - 1] ?? 0) + 1
    const capitals: number[] = []
    words.forEach((word, index) => {
        const capitalized =
            word.charAt(0).toUpperCase() + word.slice(1).toLowerCase()
        if (
            word === word.toUpperCase() &&
            word.length > 1 &&
            /[A-Z]/.test(word)
        )
            capitals.push(index)
        else if (word !== capitalized)
            throw new Error(`${word} is neither capitalized nor upper case`)
    })
    const symbols = Array.from(words.join('').toLowerCase(), (character) => {
        const symbol = ALPHABET.indexOf(character)
        if (symbol < 0)
            throw new Error(`${character} is not in the alphabet of the words`)
        return symbol
    })
    const packed = pack(symbols, 5)
    return `// Generated by scripts/generate-invoice-schemas.ts. Do not edit.
//
// The words of the element names of the XML schemas of CII D16B and UBL 2.1,
// shared by the tables of cii.rs and ubl.rs. See their notices and
// THIRD_PARTY_NOTICES.md.

/// The bits of the index of a word.
pub(super) const WORD_BITS: u32 = ${wordBits};

/// The longest element name.
pub(super) const MAX_NAME: usize = ${MAX_NAME};

/// The characters of the words in lower case.
pub(super) static ALPHABET: &[u8; ${ALPHABET.length}] = b"${ALPHABET}";

/// The number of words of each length, from one character.
#[rustfmt::skip]
pub(super) static COUNTS: [u16; ${counts.length}] = [
${numberLines(counts.map((count) => count ?? 0))}
];

/// The words in upper case; the others start with a capital letter.
#[rustfmt::skip]
pub(super) static CAPITALS: [u16; ${capitals.length}] = [
${numberLines(capitals)}
];

/// The ${symbols.length} characters of the words grouped by length, as 5-bit
/// indices of [\`ALPHABET\`].
#[rustfmt::skip]
pub(super) static WORDS: [u8; ${packed.length}] = [
${numberLines(packed)}
];
`
}

const args = parseArgs({
    options: {
        check: { type: 'boolean', default: false },
        tools: { type: 'string', default: defaultToolsDirectory },
    },
}).values

const configuration = verifiedTool(xrechnung, args.tools)
if (configuration === undefined)
    throw new Error(
        'The verified KoSIT configuration is missing: run bun scripts/validate-pdf.ts --install',
    )
const workspace = extractKositConfiguration(configuration)
let built: Tables[]
try {
    built = syntaxes.map((syntax) => buildTables(workspace, syntax))
} finally {
    rmSync(workspace, { recursive: true, force: true })
}

const words = [
    ...new Set(
        built.flatMap((tables) =>
            tables.elements.flatMap((entry) => entry.words),
        ),
    ),
].toSorted((a, b) => a.length - b.length || compare(a, b))
const wordBits = bitsFor(words.length)
if (wordBits > 16) throw new Error('Too many words')
const wordIndex = new Map(words.map((word, index) => [word, index]))
const outputs: [string, string][] = [
    ...built.map(
        (tables) =>
            [
                `${tables.syntax.module}.rs`,
                rustModule(tables, wordIndex, wordBits),
            ] as [string, string],
    ),
    ['words.rs', wordsModule(words, wordBits)],
]
for (const [file, text] of outputs) {
    writeOrCheck(
        new URL(
            `../core/src/invoice/validate/structure/${file}`,
            import.meta.url,
        ),
        text,
        args.check,
        `core/src/invoice/validate/structure/${file} is out of date: run bun scripts/generate-invoice-schemas.ts`,
    )
}
for (const tables of built) {
    const names = tables.elements.reduce(
        (sum, entry) => sum + entry.words.length,
        0,
    )
    console.log(
        `${tables.syntax.module}.rs: ${tables.types.length} types, ${tables.elements.length} elements (${names} words), ${tables.particles.length} particles, ${tables.attributes.length} attributes`,
    )
}
console.log(
    `words.rs: ${words.length} words, ${words.join('').length} characters`,
)
