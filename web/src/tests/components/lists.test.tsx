// The markers of lists through both runtimes and both engines: `start`, the
// `listitem` role of a `Text`, and the text that readers find in the PDF. How
// markers are placed is tested in `core/src/layout/tests/lists.rs`.
import { beforeAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    createEngine,
    Document,
    document,
    type Engine,
    Page,
    page,
    type PdfNode,
    renderToIrSync,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import * as React from '../../react.ts'
import { same } from '../same-bytes.ts'

const engines: Partial<Record<'native' | 'wasm', Engine>> = {}

beforeAll(async () => {
    const [native, wasm] = await Promise.all([
        createEngine({ backend: 'native', strict: true }),
        createEngine({ backend: 'wasm', strict: true }),
    ])
    Object.assign(engines, { native, wasm })
})

function onPage(children: PdfNode) {
    return (
        <Document title="Steps" lang="en" standard="pdf-ua-1">
            <Page size="A5" className="p-10">
                {children}
            </Page>
        </Document>
    )
}

const steps = (
    <View role="list" className="list-decimal pl-6" start={3}>
        <Text role="listitem">Open</Text>
        <View role="listitem">
            <Text>Clean</Text>
        </View>
    </View>
)

describe('lists', () => {
    test('a list passes its first number on, and only a list has one', () => {
        expect(renderToIrSync(onPage(steps)).pages[0]?.children).toEqual([
            {
                t: 'view',
                role: 'list',
                className: 'list-decimal pl-6',
                start: 3,
                children: [
                    { t: 'text', role: 'listitem', text: 'Open' },
                    {
                        t: 'view',
                        role: 'listitem',
                        children: [{ t: 'text', text: 'Clean' }],
                    },
                ],
            },
        ])
    })

    test('both runtimes, the functions and both engines give the same PDF', async () => {
        const { native, wasm } = engines
        if (native === undefined || wasm === undefined) throw new Error()
        const own = await native.render(onPage(steps))
        const viaReact = await React.renderToPdf(
            react(
                React.Document,
                { title: 'Steps', lang: 'en', standard: 'pdf-ua-1' },
                react(
                    React.Page,
                    { size: 'A5', className: 'p-10' },
                    react(
                        React.View,
                        {
                            role: 'list',
                            className: 'list-decimal pl-6',
                            start: 3,
                        },
                        react(React.Text, { role: 'listitem' }, 'Open'),
                        react(
                            React.View,
                            { role: 'listitem' },
                            react(React.Text, null, 'Clean'),
                        ),
                    ),
                ),
            ),
            { engine: native },
        )
        const nodes = document(
            { title: 'Steps', lang: 'en', standard: 'pdf-ua-1' },
            [
                page({ size: 'A5', className: 'p-10' }, [
                    view(
                        {
                            role: 'list',
                            className: 'list-decimal pl-6',
                            start: 3,
                        },
                        [
                            text({ role: 'listitem' }, 'Open'),
                            view({ role: 'listitem' }, [text('Clean')]),
                        ],
                    ),
                ]),
            ],
        )
        expect(same(viaReact, own)).toBe(true)
        expect(same(await native.render(nodes), own)).toBe(true)
        expect(same(await wasm.render(onPage(steps)), own)).toBe(true)
    })

    test('a number that a list cannot start with is named', async () => {
        const { native } = engines
        const broken = onPage(
            <View role="list" className="list-decimal" start={1.5}>
                <Text role="listitem">Open</Text>
            </View>,
        )
        await expect(native?.render(broken)).rejects.toThrow('start')
    })
})
