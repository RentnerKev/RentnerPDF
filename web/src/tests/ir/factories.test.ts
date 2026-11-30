import { describe, expect, test } from 'bun:test'
import { document, IR_VERSION, page, text, view } from '../../index.ts'

describe('factories', () => {
    test('build the IR from the 05-api example', () => {
        expect(
            document({ title: 'Report' }, [
                page({ size: 'A4' }, [
                    view({ className: 'flex gap-4' }, [text('Hello')]),
                ]),
            ]),
        ).toEqual({
            v: IR_VERSION,
            meta: { title: 'Report' },
            pages: [
                {
                    size: 'A4',
                    children: [
                        {
                            t: 'view',
                            className: 'flex gap-4',
                            children: [{ t: 'text', text: 'Hello' }],
                        },
                    ],
                },
            ],
        })
    })

    test('copy every attribute and leave unset ones out', () => {
        const style = { paddingTop: '15mm' }
        expect(
            document({
                title: 'T',
                author: 'A',
                subject: 'S',
                keywords: ['k'],
                lang: 'de-DE',
            }).meta,
        ).toEqual({
            title: 'T',
            author: 'A',
            subject: 'S',
            keywords: ['k'],
            lang: 'de-DE',
        })
        expect(
            page({
                size: { width: 300, height: 200 },
                orientation: 'landscape',
                className: 'p-page',
                style,
            }),
        ).toEqual({
            size: { width: 300, height: 200 },
            orientation: 'landscape',
            className: 'p-page',
            style,
        })
        expect(view({ role: 'section', lang: 'en', style })).toEqual({
            t: 'view',
            role: 'section',
            lang: 'en',
            style,
        })
        expect(
            text(
                {
                    className: 'text-sm',
                    style,
                    role: 'h1',
                    lang: 'en',
                    alt: 'Total',
                },
                42,
            ),
        ).toEqual({
            t: 'text',
            text: '42',
            className: 'text-sm',
            style,
            role: 'h1',
            lang: 'en',
            alt: 'Total',
        })
        expect(JSON.stringify(document())).toBe('{"v":0,"pages":[]}')
        expect(JSON.stringify(page({ className: undefined }, []))).toBe('{}')
    })

    test('text takes content first or after its attributes', () => {
        expect(text('Hi')).toEqual({ t: 'text', text: 'Hi' })
        expect(text(7n)).toEqual({ t: 'text', text: '7' })
        expect(text({ className: 'italic' })).toEqual({
            t: 'text',
            text: '',
            className: 'italic',
        })
    })

    test('do not share arrays with the caller', () => {
        const children = [text('a')]
        const keywords = ['x']
        const built = view({}, children)
        const meta = document({ keywords }).meta
        children.push(text('b'))
        keywords.push('y')
        expect(built.children).toHaveLength(1)
        expect(meta?.keywords).toEqual(['x'])
    })
})
