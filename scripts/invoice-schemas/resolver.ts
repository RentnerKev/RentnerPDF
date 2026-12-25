import { type SchemaSet, XSD, xsdChildren, xsdName } from './schema-set.ts'
import type {
    Attribute,
    Content,
    Declaration,
    Lexical,
    Particle,
    SimpleValue,
} from './Types/content.types.ts'
import type { XmlNode } from './Types/xml.types.ts'
import { expand } from './xml.ts'

// The resolved content models of the schema types.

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

export class Resolver {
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
