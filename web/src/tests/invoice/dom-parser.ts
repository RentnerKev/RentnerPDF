// Bun has no DOMParser. This one reads the markup of the invoice fixtures,
// and the browser tests use the real one.

interface TestElement {
    readonly tagName: string
    readonly localName: string
    readonly namespaceURI: string | null
    readonly children: TestElement[]
    textContent: string
    getAttribute(name: string): string | null
}

const entities: Readonly<Record<string, string>> = {
    amp: '&',
    lt: '<',
    gt: '>',
    quot: '"',
    apos: "'",
}
const decode = (text: string) =>
    text.replace(/&(\w+);/g, (_, name: string) => {
        const character = entities[name]
        if (character === undefined) throw new SyntaxError(`&${name};`)
        return character
    })

function createElement(
    tagName: string,
    markup: string,
    inherited: ReadonlyMap<string, string>,
) {
    const attributes = new Map(
        Array.from(
            markup.matchAll(/([\w:]+)\s*=\s*(["'])(.*?)\2/gs),
            ([, name = '', , value = '']) => [name, decode(value)] as const,
        ),
    )
    const scope = new Map(inherited)
    for (const [name, value] of attributes) {
        if (name === 'xmlns') scope.set('', value)
        else if (name.startsWith('xmlns:')) scope.set(name.slice(6), value)
    }
    const [prefix, localName] = tagName.includes(':')
        ? (tagName.split(':') as [string, string])
        : ['', tagName]
    const element: TestElement = {
        tagName,
        localName,
        namespaceURI: scope.get(prefix) ?? null,
        children: [],
        textContent: '',
        getAttribute: (name) => attributes.get(name) ?? null,
    }
    return { element, scope }
}

function parse(xml: string): TestElement {
    const { element: top, scope } = createElement('', '', new Map())
    const open = [{ element: top, scope }]
    let end = 0
    for (const { index, 0: token, groups = {} } of xml.matchAll(
        /<\?.*?\?>|<!--.*?-->|<!\[CDATA\[(?<data>.*?)\]\]>|<\/(?<closing>[\w:]+)\s*>|<(?<name>[\w:]+)(?<attributes>(?:\s+[\w:]+\s*=\s*(?:"[^"]*"|'[^']*'))*)\s*(?<empty>\/)?>|(?<text>[^<]+)/gs,
    )) {
        if (index !== end) throw new SyntaxError(xml.slice(end, index))
        end = index + token.length
        const { data, closing, name, attributes = '', empty, text } = groups
        const parent = open.at(-1)!
        const content = data ?? (text && decode(text))
        if (content !== undefined)
            for (const { element } of open) element.textContent += content
        else if (closing !== undefined) {
            if (parent.element.tagName !== closing)
                throw new SyntaxError(`</${closing}>`)
            open.pop()
        } else if (name !== undefined) {
            const next = createElement(name, attributes, parent.scope)
            parent.element.children.push(next.element)
            if (empty === undefined) open.push(next)
        }
    }
    const [root] = top.children
    if (end !== xml.length || open.length !== 1 || root === undefined)
        throw new SyntaxError('Unexpected end')
    return root
}

class TestDomParser {
    parseFromString(xml: string) {
        let root: TestElement | undefined
        try {
            root = parse(xml.replace(/^\uFEFF/, ''))
        } catch {
            // Browsers report an error as an element of the document.
        }
        return {
            documentElement: root ?? null,
            getElementsByTagName: () => (root ? [] : [{}]),
        }
    }
}

/** Runs `work` with a DOMParser, as in a browser. */
export async function withDomParser<T>(work: () => T): Promise<Awaited<T>> {
    Reflect.set(globalThis, 'DOMParser', TestDomParser)
    try {
        return await work()
    } finally {
        Reflect.deleteProperty(globalThis, 'DOMParser')
    }
}
