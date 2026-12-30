import { describe, expect, test } from 'bun:test'
import {
    cell,
    document,
    image,
    IR_VERSION,
    keep,
    link,
    page,
    pageBreak,
    RentnerPdfError,
    row,
    table,
    text,
    view,
} from '../../index.ts'

/** Expects `text(content)` to fail with `INVALID_DOCUMENT` naming `found`. */
function reject(content: unknown, found: string): void {
    let error: unknown
    try {
        text(content as string)
    } catch (caught) {
        error = caught
    }
    expect(error).toBeInstanceOf(RentnerPdfError)
    expect(error).toMatchObject({
        code: 'INVALID_DOCUMENT',
        message: `text accepts strings, numbers, placeholders, spans and notes; found ${found}`,
    })
}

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
        expect(JSON.stringify(document())).toBe('{"v":1,"pages":[]}')
        expect(JSON.stringify(page({ className: undefined }, []))).toBe('{}')
    })

    test('a dataset becomes text and is not shared with the caller', () => {
        const dataset = { line: 3, isPaid: true, name: 'a' }
        const node = view({ id: 'line', dataset }, [
            text({ dataset }, 'A'),
            image({ src: new Uint8Array([1]), alt: '', dataset }),
        ])
        dataset.line = 4
        const copied = { line: '3', isPaid: 'true', name: 'a' }
        expect(node).toMatchObject({
            id: 'line',
            dataset: copied,
            children: [{ dataset: copied }, { dataset: copied }],
        })
        expect(view({}, [])).not.toHaveProperty('dataset')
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

    test('text and links accept inline runs and a source alias', () => {
        const run = { t: 'span', role: 'strong', text: 'fresh' } as const
        expect(text(['Roasted ', run, 2n, ' days ago'])).toEqual({
            t: 'text',
            text: ['Roasted ', run, '2 days ago'],
        })
        expect(text(run).text).toEqual([run])
        expect(link({ src: '#terms' }).href).toBe('#terms')
        expect(link({ href: '#terms', src: '#other' }).href).toBe('#terms')
    })

    test('text rejects content that is not text, as JSX does', () => {
        reject(['Total: ', text('42')], 'a "text" node')
        reject(['a', { label: 'x' }], 'an object')
        reject(['a', () => 'b'], 'a function')
        expect(text(['Total: ', 42, ' €']).text).toBe('Total: 42 €')
    })

    test('text skips null, undefined and booleans, as JSX does', () => {
        const parts = ['a', null, undefined, true, false, 'b'] as unknown
        expect(text(parts as string).text).toBe('ab')
        expect(text(undefined as unknown as string).text).toBe('')
    })

    test('image keeps its bytes and copies its attributes', () => {
        const src = new Uint8Array([0x89, 0x50])
        const style = { objectFit: 'cover' } as const
        expect(image({ src })).toEqual({ t: 'image', src })
        expect(image({ src }).src).toBe(src)
        expect(
            image({
                src,
                alt: 'Logo',
                className: 'w-32',
                style,
                role: 'artifact',
            }),
        ).toEqual({
            t: 'image',
            src,
            alt: 'Logo',
            className: 'w-32',
            style,
            role: 'artifact',
        })
        const buffer = new ArrayBuffer(4)
        expect(image({ src: buffer }).src).toBe(buffer)
    })

    test('pageBreak and keep are views with break classes', () => {
        expect(pageBreak()).toEqual({
            t: 'view',
            className: 'break-after-page',
        })
        expect(keep({}, [text('a')])).toEqual({
            t: 'view',
            className: 'break-inside-avoid',
            children: [{ t: 'text', text: 'a' }],
        })
        // Own classes come last, so they can override the group's.
        expect(
            keep({ withNext: true, className: 'mt-4', role: 'section' }),
        ).toEqual({
            t: 'view',
            className: 'break-inside-avoid break-after-avoid mt-4',
            role: 'section',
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

    test('build tables, rows and cells', () => {
        const format = { minorUnits: 2, suffix: ' €' }
        const columns = [{ width: '1fr' }, { width: 80, sum: true, format }]
        const totals = { carryForwardLabel: 'a', broughtForwardLabel: 'b' }
        const built = table(
            {
                columns,
                cellClassName: 'px-2',
                repeatHeader: false,
                repeatFooter: true,
                runningTotals: totals,
                className: 'text-sm',
                style: { marginTop: 4 },
                role: 'table',
                lang: 'de',
            },
            [
                row({ header: true, className: 'font-bold' }, [
                    cell({ colSpan: 2 }, 'Items'),
                ]),
                row({ footer: true, style: { color: 'red' } }, [
                    cell({ value: 1250, rowSpan: 1, role: 'td', lang: 'en' }),
                    cell({ className: 'align-top' }, [text('x'), text('y')]),
                    cell({}, 42),
                ]),
            ],
        )
        expect(built).toEqual({
            t: 'table',
            columns: [{ width: '1fr' }, { width: 80, sum: true, format }],
            cellClassName: 'px-2',
            repeatHeader: false,
            repeatFooter: true,
            runningTotals: totals,
            className: 'text-sm',
            style: { marginTop: 4 },
            role: 'table',
            lang: 'de',
            children: [
                {
                    t: 'row',
                    header: true,
                    className: 'font-bold',
                    children: [
                        {
                            t: 'cell',
                            colSpan: 2,
                            children: [{ t: 'text', text: 'Items' }],
                        },
                    ],
                },
                {
                    t: 'row',
                    footer: true,
                    style: { color: 'red' },
                    children: [
                        {
                            t: 'cell',
                            value: 1250,
                            rowSpan: 1,
                            role: 'td',
                            lang: 'en',
                        },
                        {
                            t: 'cell',
                            className: 'align-top',
                            children: [
                                { t: 'text', text: 'x' },
                                { t: 'text', text: 'y' },
                            ],
                        },
                        {
                            t: 'cell',
                            children: [{ t: 'text', text: '42' }],
                        },
                    ],
                },
            ],
        })
        // Columns and totals are copies, not the caller's objects.
        expect(built.columns?.[0]).not.toBe(columns[0])
        expect(built.runningTotals).not.toBe(totals)
        expect(table()).toEqual({ t: 'table' })
        expect(row()).toEqual({ t: 'row' })
        expect(cell()).toEqual({ t: 'cell' })
    })
})
