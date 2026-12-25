import { bitsFor } from './bits.ts'
import { Resolver } from './resolver.ts'
import { SchemaSet } from './schema-set.ts'
import type { Content, Lexical, Particle } from './Types/content.types.ts'
import type { ElementEntry, Syntax, Tables } from './Types/tables.types.ts'

// The tables of a syntax: its types, elements, particles and attributes.

/** The longest element name that the Rust side can decode. */
export const MAX_NAME = 64

/** The CamelCase words of an element name, which concatenate to it. */
function splitWords(name: string): string[] {
    const words = name.match(/[A-Z][a-z]+|[A-Z]+(?![a-z])|[a-z]+|\d+/g) ?? []
    if (words.join('') !== name)
        throw new Error(`Cannot split ${name} into words`)
    return words
}

export function compare(a: string, b: string) {
    return a < b ? -1 : a > b ? 1 : 0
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
export function buildTables(workspace: string, syntax: Syntax): Tables {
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
