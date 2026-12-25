import { readFileSync } from 'node:fs'
import { dirname, join, relative, resolve } from 'node:path'
import type { XmlNode } from './Types/xml.types.ts'
import { expand, parseXml } from './xml.ts'

// The schema documents: their files and global definitions.

export const XSD = 'http://www.w3.org/2001/XMLSchema'

/** The namespace and local name of an XML node, which must be in XSD. */
export function xsdName(node: XmlNode): string {
    const name = expand(node, node.name)
    if (!name.startsWith(`{${XSD}}`))
        throw new Error(`Unexpected element ${node.name} in a schema`)
    return name.slice(XSD.length + 2)
}

export function xsdChildren(node: XmlNode) {
    return node.children.filter((child) => xsdName(child) !== 'annotation')
}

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
export class SchemaSet {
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
