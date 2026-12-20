import { describe, expect, test } from 'bun:test'
import type { XmlElement, XmlLimits } from '../../invoice/Types/xml-reader.ts'
import { decodeXml, readXml, XmlReadError } from '../../invoice/xml-reader.ts'

const defaults: XmlLimits = {
    maxInputBytes: Infinity,
    maxDepth: 64,
    maxElements: 1_000_000,
    maxAttributes: 1_000_000,
}

const read = (source: string, limits: Partial<XmlLimits> = {}) =>
    readXml(source, { ...defaults, ...limits })

function errorOf(work: () => unknown): XmlReadError {
    try {
        work()
    } catch (error) {
        if (error instanceof XmlReadError) return error
        throw error
    }
    throw new Error('No XmlReadError')
}

const refusal = (source: string, limits: Partial<XmlLimits> = {}) => {
    const { reason, message, line, column } = errorOf(() =>
        read(source, limits),
    )
    return { reason, message, line, column }
}

const child = (element: XmlElement, ...indices: readonly number[]) =>
    indices.reduce((parent, index) => {
        const next = parent.children[index]
        if (next === undefined) throw new Error(`No child ${index}`)
        return next
    }, element)

describe('the XML reader', () => {
    test('resolves the namespaces of elements and attributes', () => {
        const root =
            read(`<a:root xmlns:a="urn:a" xmlns="urn:default" b:id="1" xmlns:b="urn:b" plain="2" xml:lang="de">
    <item/><a:item/><item/>
    <inner xmlns=""><item/></inner>
    <a:item xmlns:a="urn:other"/>
</a:root>`)
        expect(root).toMatchObject({
            name: 'a:root',
            localName: 'root',
            namespace: 'urn:a',
            parent: undefined,
            index: 1,
        })
        expect(root.attributes).toEqual([
            {
                name: 'xmlns:a',
                localName: 'a',
                namespace: 'http://www.w3.org/2000/xmlns/',
                value: 'urn:a',
            },
            {
                name: 'xmlns',
                localName: 'xmlns',
                namespace: 'http://www.w3.org/2000/xmlns/',
                value: 'urn:default',
            },
            { name: 'b:id', localName: 'id', namespace: 'urn:b', value: '1' },
            {
                name: 'xmlns:b',
                localName: 'b',
                namespace: 'http://www.w3.org/2000/xmlns/',
                value: 'urn:b',
            },
            { name: 'plain', localName: 'plain', namespace: '', value: '2' },
            {
                name: 'xml:lang',
                localName: 'lang',
                namespace: 'http://www.w3.org/XML/1998/namespace',
                value: 'de',
            },
        ])
        expect(
            root.children.map(({ name, namespace, index, parent }) => ({
                name,
                namespace,
                index,
                parent: parent?.name,
            })),
        ).toEqual([
            {
                name: 'item',
                namespace: 'urn:default',
                index: 1,
                parent: 'a:root',
            },
            { name: 'a:item', namespace: 'urn:a', index: 1, parent: 'a:root' },
            {
                name: 'item',
                namespace: 'urn:default',
                index: 2,
                parent: 'a:root',
            },
            { name: 'inner', namespace: '', index: 1, parent: 'a:root' },
            {
                name: 'a:item',
                namespace: 'urn:other',
                index: 1,
                parent: 'a:root',
            },
        ])
        expect(child(root, 3, 0).namespace).toBe('')
    })

    test('resolves references and keeps CDATA, without markup', () => {
        const root = read(
            '<a>&lt;&gt;&amp;&apos;&quot;&#65;&#x42;&#x1F600;<!-- note --><?pi data?><![CDATA[<b>&amp;]]>,<b>child</b>tail</a>',
        )
        expect(root.text).toBe(`<>&'"AB\u{1F600}<b>&amp;,tail`)
        expect(child(root, 0).text).toBe('child')
    })

    test('normalizes line breaks and the white space of attributes', () => {
        const root = read(
            '<a v="x&#10;y\tz\r\nw&#13;" w=\'"q"\'>one\r\ntwo\rthree&#13;<![CDATA[\r\n]]></a>',
        )
        expect(root.attributes.map(({ value }) => value)).toEqual([
            'x\ny z w\r',
            '"q"',
        ])
        expect(root.text).toBe('one\ntwo\nthree\r\n')
    })

    test('gives the line and column of each start tag', () => {
        const root = read(
            '<?xml version="1.0"?>\r\n<root>\r\n  <a/>\r<b/>\n\t<c/>\u{1F600}<d/></root>',
        )
        expect(
            [root, ...root.children].map(({ name, line, column }) => [
                name,
                line,
                column,
            ]),
        ).toEqual([
            ['root', 2, 1],
            ['a', 3, 3],
            ['b', 4, 1],
            ['c', 5, 2],
            ['d', 5, 8],
        ])
    })

    test('reads a declaration, comments and processing instructions around the root', () => {
        const root = read(
            "<?xml version='1.0' encoding='UTF-8' standalone='yes'?>\n<!-- a -->\n<?pi?>\n<root/>\n<!-- b -->\n",
        )
        expect(root.name).toBe('root')
    })

    test('reads deeply nested elements without recursion', () => {
        const depth = 100_000
        const root = read(`${'<a>'.repeat(depth)}${'</a>'.repeat(depth)}`, {
            maxDepth: Infinity,
        })
        let element = root
        let levels = 1
        while (element.children[0] !== undefined) {
            element = element.children[0]
            levels += 1
        }
        expect(levels).toBe(depth)
    })

    test('refuses malformed XML with the position of the error', () => {
        const cases: readonly (readonly [string, string, number, number])[] = [
            ['', 'The document has no root element', 1, 1],
            ['no markup', 'Expected the root element', 1, 1],
            ['<a>', 'The element a is not closed', 1, 4],
            ['<a', 'The start tag of a is not closed', 1, 3],
            ['<a>\n  </b>', 'Expected </a> instead of </b>', 2, 3],
            ['<a><b></a></b>', 'Expected </b> instead of </a>', 1, 7],
            ['<a></a >x', 'Unexpected content after the root element', 1, 9],
            ['<a/><b/>', 'Unexpected content after the root element', 1, 5],
            ['<1a/>', 'Expected a name', 1, 2],
            ['<a b=1/>', 'Expected the quoted value of b', 1, 6],
            [
                '<a b="1"c="2"/>',
                'Expected white space before an attribute',
                1,
                9,
            ],
            ['<a b/>', 'Expected = after the attribute b', 1, 5],
            ['<a b="1/>', 'The value of b is not closed', 1, 10],
            ['<a b="<"/>', 'An attribute value must not contain <', 1, 7],
            ['<a x="1" x="2"/>', 'The attribute x is repeated', 1, 10],
            [
                '<a xmlns:p="u" xmlns:q="u" p:x="1" q:x="2"/>',
                'The attribute q:x is repeated',
                1,
                36,
            ],
            ['<p:a/>', 'The prefix p is not declared', 1, 1],
            ['<a p:b="1"/>', 'The prefix p is not declared', 1, 4],
            ['<a xmlns:p=""/>', 'The prefix p cannot be undeclared', 1, 4],
            ['<xmlns:a/>', 'An element cannot have the prefix xmlns', 1, 1],
            [
                '<a xmlns:xml="urn:x"/>',
                'The prefix xml belongs to the XML namespace only',
                1,
                4,
            ],
            [
                '<a xmlns:xmlns="urn:x"/>',
                'The xmlns namespace cannot be declared',
                1,
                4,
            ],
            ['<a>&unknown;</a>', 'The entity unknown is not declared', 1, 4],
            [
                '<a>&#0;</a>',
                'The reference &#0; is not a character of XML',
                1,
                4,
            ],
            [
                '<a>&#xD800;</a>',
                'The reference &#xD800; is not a character of XML',
                1,
                4,
            ],
            ['<a>& b</a>', 'Expected a reference after &', 1, 4],
            ['<a b="&c"/>', 'Expected a reference after &', 1, 7],
            ['<a>]]></a>', 'Text must not contain ]]>', 1, 4],
            ['<a><![CDATA[x</a>', 'The CDATA section is not closed', 1, 18],
            ['<a><!-- x -- y --></a>', 'A comment must not contain --', 1, 11],
            ['<a><!-- x </a>', 'The comment is not closed', 1, 15],
            ['<a><?pi</a>', 'The processing instruction is not closed', 1, 12],
            ['<a><?pi!x?></a>', 'Expected white space after the target', 1, 8],
            ['<a><!ELEMENT a ANY></a>', 'Unexpected markup declaration', 1, 4],
            [
                ' <?xml version="1.0"?><a/>',
                'The XML declaration must start the document',
                1,
                2,
            ],
            [
                '<?xml version="2.0"?><a/>',
                'The XML declaration is not valid',
                1,
                1,
            ],
            [
                '<a>\u0001</a>',
                'The character U+0001 is not allowed in XML',
                1,
                4,
            ],
            [
                '<a>\uD800</a>',
                'The character U+D800 is not allowed in XML',
                1,
                4,
            ],
            [
                '<a>\uFFFE</a>',
                'The character U+FFFE is not allowed in XML',
                1,
                4,
            ],
        ]
        for (const [source, message, line, column] of cases)
            expect([source, refusal(source)]).toEqual([
                source,
                { reason: 'syntax', message, line, column },
            ])
    })

    test('refuses document type declarations', () => {
        const message = 'Document type declarations are not allowed'
        for (const [source, line, column] of [
            ['<!DOCTYPE a [<!ENTITY b "c">]><a>&b;</a>', 1, 1],
            [
                '<?xml version="1.0"?>\n<!DOCTYPE a SYSTEM "file:///etc/hosts"><a/>',
                2,
                1,
            ],
            [
                `<!DOCTYPE lolz [<!ENTITY lol "lol"><!ENTITY lol2 "&lol;&lol;&lol;">]><lolz>&lol2;</lolz>`,
                1,
                1,
            ],
            ['<a><!DOCTYPE b></a>', 1, 4],
        ] as const)
            expect(refusal(source)).toEqual({
                reason: 'doctype',
                message,
                line,
                column,
            })
    })

    test('refuses XML beyond its limits', () => {
        expect(refusal('<a><b><c><d/></c></b></a>', { maxDepth: 3 })).toEqual({
            reason: 'limit',
            message: 'The elements are nested deeper than 3 levels',
            line: 1,
            column: 10,
        })
        expect(read('<a><b><c/></b></a>', { maxDepth: 3 }).name).toBe('a')
        expect(refusal(`${'<a>'.repeat(65)}${'</a>'.repeat(65)}`).message).toBe(
            'The elements are nested deeper than 64 levels',
        )
        expect(refusal('<a><b/>\n<c/></a>', { maxElements: 2 })).toEqual({
            reason: 'limit',
            message: 'The document has more than 2 elements',
            line: 2,
            column: 1,
        })
        expect(
            refusal('<a x="1"><b y="2" z="3"/></a>', { maxAttributes: 2 }),
        ).toEqual({
            reason: 'limit',
            message: 'The document has more than 2 attributes',
            line: 1,
            column: 10,
        })
        expect(
            read('<a xmlns="urn:a" x="1"/>', { maxAttributes: 2 }).name,
        ).toBe('a')
    })
})

const declared = (encoding: string, text = 'Käufer €') =>
    `<?xml version="1.0" encoding="${encoding}"?><a>${text}</a>`

function refused(bytes: Uint8Array) {
    const { reason, message } = errorOf(() => decodeXml(bytes))
    return { reason, message }
}

describe('the decoding of XML bytes', () => {
    test('follows the byte order mark or the encoding declaration', () => {
        const utf16 = Buffer.from(`\uFEFF${declared('UTF-16')}`, 'utf16le')
        const cases = [
            Buffer.from('<a>Käufer €</a>'),
            Buffer.from('\uFEFF<a>Käufer €</a>'),
            Buffer.from(declared('utf-8')),
            utf16,
            Buffer.from(utf16).swap16(),
            // UTF-16 without a byte order mark, recognized by `<?`.
            utf16.subarray(2),
            Buffer.from(utf16).swap16().subarray(2),
            Buffer.from(declared('windows-1252', 'Käufer \x80'), 'latin1'),
        ]
        for (const bytes of cases)
            expect(read(decodeXml(bytes)).text).toBe('Käufer €')
        expect(
            read(
                decodeXml(
                    Buffer.from(declared('ISO-8859-1', 'Käufer'), 'latin1'),
                ),
            ).text,
        ).toBe('Käufer')
    })

    test('refuses unknown encodings and invalid bytes', () => {
        expect(refused(Buffer.from(declared('x-unknown')))).toEqual({
            reason: 'encoding',
            message: 'The encoding x-unknown is not supported',
        })
        expect(refused(Buffer.from('<a>Käufer</a>', 'latin1'))).toEqual({
            reason: 'encoding',
            message: 'The XML is not valid utf-8',
        })
        expect(refused(Buffer.from(declared('UTF-16')))).toEqual({
            reason: 'encoding',
            message: 'The XML declares UTF-16 but has no byte order mark of it',
        })
    })
})
