// The runtimes called directly, as code without a JSX transform does (the
// benchmark harness, for example).
import { describe, expect, test } from 'bun:test'
import {
    Document,
    isElement,
    Page,
    renderToIrSync,
    Text,
    text,
    View,
} from '../index.ts'
import { Fragment, jsx, jsxs } from '../jsx-runtime.ts'
import { sourceOf } from '../jsx/source.ts'

describe('jsx-runtime', () => {
    test('creates lazy elements without source locations', () => {
        const element = jsx(Text, { className: 'text-sm', children: 'Hi' })
        expect(isElement(element)).toBe(true)
        expect(element).toMatchObject({
            type: Text,
            props: { className: 'text-sm', children: 'Hi' },
        })
        expect(element.source).toBeUndefined()
        expect(sourceOf(element)).toBeUndefined()
    })

    test('builds documents with jsx, jsxs and Fragment', () => {
        const ir = renderToIrSync(
            jsx(Document, {
                title: 'Hello',
                children: jsx(Page, {
                    size: 'A5',
                    children: jsxs(Fragment, {
                        children: [jsx(Text, { children: 'a' }), jsx(View, {})],
                    }),
                }),
            }),
        )
        expect(ir.pages).toEqual([
            { size: 'A5', children: [text('a'), { t: 'view' }] },
        ])
        expect(ir.meta).toEqual({ title: 'Hello' })
    })

    test('components are not called directly', () => {
        expect(() => Text({ children: 'x' })).toThrow(
            '<Text> is a built-in RentnerPDF component; use it in JSX or with jsx() instead of calling it',
        )
    })
})
