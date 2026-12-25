export interface XmlNode {
    readonly name: string
    readonly attributes: Readonly<Record<string, string>>
    readonly children: XmlNode[]
    /** The namespace bindings in scope by prefix, '' for the default. */
    readonly scope: ReadonlyMap<string, string>
}

export interface XmlFile {
    readonly root: XmlNode
    readonly comments: readonly string[]
}
