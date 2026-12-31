// `usePdf` compares documents by content, so a component that creates a new
// element on every render does not start a render each time.
import { describe, expect, test } from 'bun:test'
import { createElement, lazy, useMemo } from 'react'
import {
    Document,
    Image,
    Page,
    Text,
    View,
} from '../../components/components.ts'
import { document, image, page, text } from '../../ir/factories.ts'
import { sameDocument } from '../../react/same-document.ts'

function invoice(customer: string, logo: Uint8Array) {
    return (
        <Document title="Invoice">
            <Page className="p-8">
                <Image src={logo} className="w-24" />
                <View style={{ paddingTop: 12 }}>
                    <Text>{customer}</Text>
                </View>
                {[1, 2].map((line) => (
                    <Text key={line}>Line {line}</Text>
                ))}
            </Page>
        </Document>
    )
}

function Custom() {
    return <Text>a</Text>
}

function Other() {
    return <Text>a</Text>
}

/** A component of React with a hook. */
function Invoice({ customer }: { customer: string }) {
    return useMemo(() => customer, [customer])
}

function Notice() {
    return 'Hello'
}

function irDocument(bytes: Uint8Array) {
    return document({ title: 'IR' }, [
        page({ size: 'A5' }, [text('Hello'), image({ src: bytes })]),
    ])
}

function invoiceOf(customer: string, key?: string) {
    return createElement(
        Invoice,
        { customer, key },
        createElement('p', null, 'Hello'),
    )
}

describe('sameDocument', () => {
    test('new elements with equal props are the same document', () => {
        expect(
            sameDocument(
                invoice('ACME', new Uint8Array([1, 2, 3])),
                invoice('ACME', new Uint8Array([1, 2, 3])),
            ),
        ).toBe(true)
    })

    test('a changed text, prop, image or component is another document', () => {
        const logo = new Uint8Array([1, 2, 3])
        expect(
            sameDocument(invoice('ACME', logo), invoice('ACME GmbH', logo)),
        ).toBe(false)
        expect(
            sameDocument(
                invoice('ACME', logo),
                invoice('ACME', new Uint8Array([1, 2, 4])),
            ),
        ).toBe(false)
        expect(
            sameDocument(<Text className="p-2">a</Text>, <Text>a</Text>),
        ).toBe(false)
        expect(sameDocument(<Text>a</Text>, <View>a</View>)).toBe(false)
        expect(sameDocument(<Custom />, <Other />)).toBe(false)
    })

    test('React elements compare by component, key and properties', () => {
        expect(sameDocument(invoiceOf('ACME'), invoiceOf('ACME'))).toBe(true)
        expect(sameDocument(invoiceOf('ACME'), invoiceOf('Other'))).toBe(false)
        expect(sameDocument(invoiceOf('ACME'), invoiceOf('ACME', 'b'))).toBe(
            false,
        )
        // Lazy components are plain objects with their own state.
        expect(
            sameDocument(
                createElement(
                    lazy(async () => ({ default: Invoice })),
                    { customer: 'ACME' },
                ),
                createElement(lazy(async () => ({ default: Notice }))),
            ),
        ).toBe(false)
    })

    test('IR documents compare by value, bytes by content', () => {
        expect(
            sameDocument(
                irDocument(new Uint8Array([1, 2])),
                irDocument(new Uint8Array([1, 2])),
            ),
        ).toBe(true)
        expect(
            sameDocument(
                irDocument(new Uint8Array([1, 2])),
                irDocument(new Uint8Array([1, 3])),
            ),
        ).toBe(false)
        expect(
            sameDocument(new Uint8Array([1, 2]).buffer, new Uint8Array([1, 2])),
        ).toBe(true)
    })

    test('shared styles compare with each counterpart in the document', () => {
        const shared = { paddingTop: 12 }
        const original = (
            <Page>
                <View style={shared} />
                <Text style={shared}>Hello</Text>
            </Page>
        )
        function styled(paddingTop: number) {
            return (
                <Page>
                    <View style={{ ...shared }} />
                    <Text style={{ paddingTop }}>Hello</Text>
                </Page>
            )
        }
        expect(sameDocument(original, styled(12))).toBe(true)
        expect(sameDocument(original, styled(13))).toBe(false)
    })

    test('compares cycles by pair and checks fields after the back edge', () => {
        interface Cycle {
            children: Cycle[]
            title: string
        }
        function cyclic(title: string): Cycle {
            const node: Cycle = { children: [], title }
            node.children.push(node)
            return node
        }
        expect(sameDocument(cyclic('same'), cyclic('same'))).toBe(true)
        expect(sameDocument(cyclic('same'), cyclic('changed'))).toBe(false)
        const left = cyclic('same')
        const right: Cycle = { children: [cyclic('changed')], title: 'same' }
        expect(sameDocument(left, right)).toBe(false)
    })

    test('revisits getters on shared objects outside the active comparison', () => {
        let reads = 0
        const left = {
            get paddingTop() {
                return ++reads
            },
        }
        const right = { paddingTop: 1 }
        expect(sameDocument([left, left], [right, right])).toBe(false)
        expect(reads).toBe(2)
    })

    test('compares aligned words, trailing bytes and unaligned views', () => {
        const bytes = Uint8Array.of(1, 2, 3, 4, 5, 6, 7, 8, 9)
        const aligned = new Uint8Array(13).subarray(4)
        aligned.set(bytes)
        expect(sameDocument(bytes, aligned)).toBe(true)
        aligned[5] = 0
        expect(sameDocument(bytes, aligned)).toBe(false)
        aligned.set(bytes)
        aligned[8] = 0
        expect(sameDocument(bytes, aligned)).toBe(false)

        const unaligned = new Uint8Array(10).subarray(1)
        unaligned.set(bytes)
        expect(sameDocument(bytes, unaligned)).toBe(true)
        unaligned[5] = 0
        expect(sameDocument(bytes, unaligned)).toBe(false)
    })

    test('bytes that a component reads as other numbers are not the same', () => {
        const bytes = Uint8Array.of(255, 0)
        expect(sameDocument(bytes, bytes.buffer)).toBe(true)
        expect(sameDocument(bytes, Buffer.from(bytes))).toBe(true)
        expect(sameDocument(bytes, new Int8Array(bytes))).toBe(false)
        expect(sameDocument(new Int8Array(bytes), new Int8Array(bytes))).toBe(
            true,
        )
        expect(
            sameDocument(
                new Uint16Array(bytes.buffer),
                new Int16Array(bytes.buffer),
            ),
        ).toBe(false)
    })

    test('promises, class instances and differing shapes compare by identity', () => {
        const promise = Promise.resolve('x')
        expect(sameDocument(promise, promise)).toBe(true)
        expect(sameDocument(promise, Promise.resolve('x'))).toBe(false)
        expect(sameDocument({ a: 1 }, { a: 1, b: undefined })).toBe(false)
        expect(sameDocument([1], { 0: 1, length: 1 })).toBe(false)
        expect(sameDocument(null, undefined)).toBe(false)
        expect(sameDocument(Number.NaN, Number.NaN)).toBe(true)
    })

    test('dates compare by timestamp and preserve mixed types', () => {
        expect(sameDocument(new Date(0), new Date(0))).toBe(true)
        expect(sameDocument(new Date(0), new Date(1))).toBe(false)
        expect(sameDocument(new Date(NaN), new Date(NaN))).toBe(true)
        expect(sameDocument(new Date(NaN), new Date(0))).toBe(false)
        expect(sameDocument(new Date(0), new Date(NaN))).toBe(false)
        expect(sameDocument(new Date(0), 0)).toBe(false)
        expect(sameDocument({}, new Date(0))).toBe(false)
    })
})
