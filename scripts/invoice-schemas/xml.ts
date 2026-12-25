import type { XmlFile, XmlNode } from './Types/xml.types.ts'

// A small XML reader for the schema files.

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
export function parseXml(text: string, file: string): XmlFile {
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
export function expand(node: XmlNode, qualified: string): string {
    const colon = qualified.indexOf(':')
    const prefix = colon < 0 ? '' : qualified.slice(0, colon)
    const namespace = node.scope.get(prefix)
    if (namespace === undefined && prefix !== '')
        throw new Error(`Undeclared prefix in ${qualified}`)
    return `{${namespace ?? ''}}${qualified.slice(colon + 1)}`
}
