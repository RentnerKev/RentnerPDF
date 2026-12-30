// Form fields in the layout, in both runtimes and as nodes, read back from
// rendered pages of both engines.
import { beforeAll, describe, expect, test } from 'bun:test'
import { createElement as react } from 'react'
import {
    ButtonField,
    CheckboxField,
    createEngine,
    Document,
    document,
    type Engine,
    formField,
    Header,
    ListField,
    Page,
    page,
    RadioField,
    render,
    renderToIrSync,
    SelectField,
    Text,
    text,
    TextField,
    View,
} from '../../index.ts'
import type { PdfNode } from '../../jsx/Types/element.types.ts'
import * as React from '../../react.ts'
import { openPdf, type PdfFormField } from '../../viewer.ts'
import { same } from '../same-bytes.ts'
import { settle } from '../settle.ts'

const size = { width: 300, height: 300 }
const countries = [{ value: 'DE', label: 'Germany' }, 'Austria']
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
        <Document title="Form" lang="en">
            <Page size={size}>{children}</Page>
        </Document>
    )
}

const everyField = [
    <TextField
        name="note"
        label="Note"
        value={'One\nTwo'}
        multiline
        rows={2}
        className="rounded"
    />,
    <CheckboxField name="terms" label="Terms" checked data-kind="legal" />,
    <RadioField name="pay" label="Invoice" value="invoice" checked />,
    <RadioField name="pay" label="Debit" value="debit" />,
    <SelectField
        name="country"
        label="Country"
        options={countries}
        value="DE"
    />,
    <ListField
        name="topics"
        label="Topics"
        options={['A', 'B', 'C']}
        values={['A', 'C']}
        multiple
    />,
    <ButtonField name="reset" label="Clear" action="reset" />,
    <ButtonField
        name="send"
        label="Send"
        action="submit"
        url="https://example.com/form"
    >
        <Text>Send now</Text>
    </ButtonField>,
]

/** The same fields as React elements. */
const inReact = [
    react(React.TextField, {
        key: 1,
        name: 'note',
        label: 'Note',
        value: 'One\nTwo',
        multiline: true,
        rows: 2,
        className: 'rounded',
    }),
    react(React.CheckboxField, {
        key: 2,
        name: 'terms',
        label: 'Terms',
        checked: true,
        dataset: { kind: 'legal' },
    }),
    react(React.RadioField, {
        key: 3,
        name: 'pay',
        label: 'Invoice',
        value: 'invoice',
        checked: true,
    }),
    react(React.RadioField, {
        key: 4,
        name: 'pay',
        label: 'Debit',
        value: 'debit',
    }),
    react(React.SelectField, {
        key: 5,
        name: 'country',
        label: 'Country',
        options: countries,
        value: 'DE',
    }),
    react(React.ListField, {
        key: 6,
        name: 'topics',
        label: 'Topics',
        options: ['A', 'B', 'C'],
        values: ['A', 'C'],
        multiple: true,
    }),
    react(React.ButtonField, {
        key: 7,
        name: 'reset',
        label: 'Clear',
        action: 'reset',
    }),
    react(
        React.ButtonField,
        {
            key: 8,
            name: 'send',
            label: 'Send',
            action: 'submit',
            url: 'https://example.com/form',
        },
        react(React.Text, null, 'Send now'),
    ),
]

const asNodes = [
    formField({
        type: 'text',
        name: 'note',
        label: 'Note',
        value: 'One\nTwo',
        multiline: true,
        rows: 2,
        className: 'rounded',
    }),
    formField({
        type: 'checkbox',
        name: 'terms',
        label: 'Terms',
        checked: true,
        dataset: { kind: 'legal' },
    }),
    formField({
        type: 'radio',
        name: 'pay',
        label: 'Invoice',
        value: 'invoice',
        checked: true,
    }),
    formField({ type: 'radio', name: 'pay', label: 'Debit', value: 'debit' }),
    formField({
        type: 'select',
        name: 'country',
        label: 'Country',
        options: countries,
        value: 'DE',
    }),
    formField({
        type: 'list',
        name: 'topics',
        label: 'Topics',
        options: ['A', 'B', 'C'],
        values: ['A', 'C'],
        multiple: true,
    }),
    formField({
        type: 'button',
        name: 'reset',
        label: 'Clear',
        action: 'reset',
    }),
    formField(
        {
            type: 'button',
            name: 'send',
            label: 'Send',
            action: 'submit',
            url: 'https://example.com/form',
        },
        [text('Send now')],
    ),
]

/** The fields that the viewer finds on the first page. */
async function fieldsOf(pdf: Uint8Array): Promise<readonly PdfFormField[]> {
    const opened = await openPdf(pdf)
    try {
        return (await opened.getPageContent(0)).fields
    } finally {
        opened.close()
    }
}

async function message(field: PdfNode): Promise<string> {
    return String(await settle(render(onPage(field))))
}

describe('form fields', () => {
    test('become views with a field and their own box', () => {
        const input = renderToIrSync(onPage(everyField))
        expect(input.pages[0]?.children).toEqual(asNodes)
        expect(asNodes[0]).toEqual({
            t: 'view',
            className: 'rounded',
            field: {
                type: 'text',
                name: 'note',
                label: 'Note',
                value: 'One\nTwo',
                multiline: true,
                rows: 2,
            },
        })
        expect(asNodes[1]).toMatchObject({ dataset: { kind: 'legal' } })
        // A button without children shows its label.
        expect(asNodes[6]).toMatchObject({
            children: [{ t: 'text', text: 'Clear' }],
        })
    })

    test('a button without anything to show has its label', async () => {
        const props = { name: 'a', label: 'Clear', action: 'reset' } as const
        const [shown] = renderToIrSync(onPage([<ButtonField {...props} />]))
            .pages[0]!.children!
        expect(shown).toEqual(formField({ type: 'button', ...props }))
        const expected = await engines.native!.render(
            <Document lang="en" title="Form">
                <Page>
                    <ButtonField {...props} />
                </Page>
            </Document>,
        )
        const empty = [null, [], '', false, [null, [false]]]
        for (const children of empty) {
            const [own] = renderToIrSync(
                onPage([<ButtonField {...props}>{children}</ButtonField>]),
            ).pages[0]!.children!
            expect(own).toEqual(shown)
        }
        const inReactToo = await Promise.all(
            empty.map((children) =>
                React.renderToPdf(
                    react(
                        React.Document,
                        { title: 'Form', lang: 'en' },
                        react(
                            React.Page,
                            null,
                            react(React.ButtonField, { ...props, children }),
                        ),
                    ),
                    { engine: engines.native! },
                ),
            ),
        )
        for (const pdf of inReactToo) expect(same(pdf, expected)).toBe(true)
    })

    test('both engines, React and the nodes make the same bytes', async () => {
        const attributes = { title: 'Form', lang: 'en' }
        const expected = await engines.native!.render(onPage(everyField))
        const others = await Promise.all([
            engines.wasm!.render(onPage(everyField)),
            React.renderToPdf(
                react(
                    React.Document,
                    attributes,
                    react(React.Page, { size }, inReact),
                ),
                { engine: engines.native! },
            ),
            engines.native!.render(
                document(attributes, [page({ size }, asNodes)]),
            ),
        ])
        for (const pdf of others) expect(same(pdf, expected)).toBe(true)
    })

    test('the viewer reads every field with its value and options', async () => {
        const fields = await fieldsOf(
            await engines.native!.render(onPage(everyField)),
        )
        expect(
            fields.map(({ name, label, type, value }) => [
                name,
                label,
                type,
                value,
            ]),
        ).toEqual([
            ['note', 'Note', 'text', 'One\nTwo'],
            ['terms', 'Terms', 'checkbox', 'Yes'],
            ['pay', 'Invoice', 'radio', 'invoice'],
            ['pay', 'Debit', 'radio', 'invoice'],
            ['country', 'Country', 'select', 'DE'],
            ['topics', 'Topics', 'select', 'A\nC'],
        ])
        expect(fields[0]).toMatchObject({ multiline: true })
        expect(fields[2]).toMatchObject({ exportValue: 'invoice' })
        expect(fields[4]?.options).toEqual([
            { value: 'DE', label: 'Germany' },
            { value: 'Austria', label: 'Austria' },
        ])
        expect(fields[5]).toMatchObject({ list: true, multiple: true })
    })

    test('keep what was filled in with the viewer', async () => {
        const opened = await openPdf(
            await engines.native!.render(onPage(everyField)),
        )
        const formValues = {
            note: 'Three',
            terms: '',
            pay: 'debit',
            country: 'Austria',
            topics: 'B\nC',
        }
        const saved = await opened.getPdfBlob({ formValues })
        opened.close()
        const fields = await fieldsOf(new Uint8Array(await saved.arrayBuffer()))
        expect(
            Object.fromEntries(fields.map(({ name, value }) => [name, value])),
        ).toEqual(formValues)
    })

    test('take part in the layout like a view', async () => {
        const [first, second, box] = await fieldsOf(
            await engines.native!.render(
                onPage(
                    <View className="p-5">
                        <View className="grid grid-cols-2 gap-[20px]">
                            <TextField name="a" label="A" />
                            <TextField name="b" label="B" className="h-10" />
                        </View>
                        <CheckboxField
                            name="c"
                            label="C"
                            className="mt-[20px] size-[40px]"
                        />
                    </View>,
                ),
            ),
        )
        // Two columns of 127.5 pt on the 270 pt between the padding. The place
        // to click is inside of the border.
        expect(first).toMatchObject({ x: 16.75, y: 15.75, width: 124 })
        expect(second).toMatchObject({ x: 159.25, width: 124, height: 28.5 })
        expect(box).toMatchObject({ x: 15.75, y: 60.75, width: 28.5 })
    })

    test('a field in a header is one field on every page', async () => {
        const pdf = await engines.native!.render(
            <Document lang="en" title="Form">
                <Page size={size}>
                    <Header>
                        <TextField
                            name="reference"
                            label="Reference"
                            value="42"
                        />
                    </Header>
                    <View className="h-10 break-after-page" />
                    <View className="h-10" />
                </Page>
            </Document>,
        )
        const opened = await openPdf(pdf)
        const pages = await Promise.all([
            opened.getPageContent(0),
            opened.getPageContent(1),
        ])
        opened.close()
        for (const { fields } of pages) {
            expect(fields).toMatchObject([{ name: 'reference', value: '42' }])
        }
    })

    test('a wrong field is explained where it is', async () => {
        expect(
            await message([
                <TextField name="a" label="A" />,
                <CheckboxField name="a" label="B" />,
            ]),
        ).toContain('duplicate form field name "a"')
        expect(await message(<TextField name="a" label="" />)).toContain(
            'needs an accessible label',
        )
        expect(
            await message(
                <SelectField name="a" label="A" options={['1']} value="2" />,
            ),
        ).toContain('no option has the value "2"')
        expect(
            await message(<ButtonField name="a" label="A" action="submit" />),
        ).toContain('a submit button needs the address in `url`')
        expect(
            await message(
                <ButtonField name="a" label="A" action="reset">
                    <TextField name="b" label="B" />
                </ButtonField>,
            ),
        ).toContain(
            'a button cannot contain a link, a note or another form field',
        )
        const nested: Record<string, unknown> = {
            name: 'a',
            label: 'A',
            children: <Text>No</Text>,
        }
        expect(
            await message(
                <TextField {...(nested as { name: 'a'; label: 'A' })} />,
            ),
        ).toContain('only a button can have content of its own')
    })

    test('PDF/A and PDF/UA refuse the fields of the layout', async () => {
        const failures = await Promise.all(
            (['pdf-a-2b', 'pdf-ua-1'] as const).map((standard) =>
                settle(
                    render(
                        <Document
                            standard={standard}
                            title="Form"
                            lang="en"
                            creationDate="2026-12-01"
                        >
                            <Page>
                                <TextField name="a" label="A" />
                            </Page>
                        </Document>,
                    ),
                ),
            ),
        )
        for (const failure of failures) {
            expect(failure).toMatchObject({ code: 'STANDARD_VIOLATION' })
        }
    })

    test('reports a property that a field does not know in both runtimes', async () => {
        const unknown = { placeholder: 'Your name' }
        const engine = await createEngine({ backend: 'native' })
        const own = await engine.renderDetailed(
            onPage(<TextField name="a" label="A" {...unknown} />),
        )
        const other = await React.renderToPdfDetailed(
            react(
                React.Document,
                null,
                react(
                    React.Page,
                    null,
                    react(React.TextField, {
                        name: 'a',
                        label: 'A',
                        ...unknown,
                    }),
                ),
            ),
            { engine },
        )
        for (const { warnings } of [own, other]) {
            expect(warnings).toHaveLength(1)
            expect(warnings[0]?.message).toContain('<TextField>')
            expect(warnings[0]?.message).toContain('placeholder')
        }
    })
})
