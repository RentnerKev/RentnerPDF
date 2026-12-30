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
    <RadioField name="pay" label="Debit" value="debit" hideLabel />,
    <RadioField
        name="delivery"
        label="Delivery"
        options={['Standard', { value: 'fast', label: 'Express' }]}
        value="fast"
        required
        id="delivery"
        className="flex-row"
        classNames={{ root: 'mt-4', label: 'font-bold' }}
    />,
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
    <ButtonField label="Clear" action="reset" />,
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
        hideLabel: true,
    }),
    react(React.RadioField, {
        key: 9,
        name: 'delivery',
        label: 'Delivery',
        options: ['Standard', { value: 'fast', label: 'Express' }],
        value: 'fast',
        required: true,
        id: 'delivery',
        className: 'flex-row',
        classNames: { root: 'mt-4', label: 'font-bold' },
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
    react(React.ButtonField, { key: 7, label: 'Clear', action: 'reset' }),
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
    formField({
        type: 'radio',
        name: 'pay',
        label: 'Debit',
        value: 'debit',
        hideLabel: true,
    }),
    formField({
        type: 'radio',
        name: 'delivery',
        label: 'Delivery',
        options: ['Standard', { value: 'fast', label: 'Express' }],
        value: 'fast',
        required: true,
        id: 'delivery',
        className: 'flex-row',
        classNames: { root: 'mt-4', label: 'font-bold' },
    }),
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
    formField({ type: 'button', label: 'Clear', action: 'reset' }),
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

const above = 'flex flex-col gap-[0.25em] break-inside-avoid'
const beside = 'flex items-baseline gap-[0.5em] break-inside-avoid'

/** A label that only the eye needs, because the field tells it as well. */
function drawn(label: string) {
    return text({ role: 'artifact' }, label)
}

/** A field of 60 pt with its label below an empty box. */
function below(space: string) {
    return onPage([
        <View className={space} />,
        <TextField name="a" label="Label" className="h-[60pt]" />,
    ])
}

describe('form fields', () => {
    test('become views with a field and their label', () => {
        const input = renderToIrSync(onPage(everyField))
        expect(input.pages[0]?.children).toEqual(asNodes)
        expect(asNodes[0]).toEqual({
            t: 'view',
            className: above,
            children: [
                drawn('Note'),
                {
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
                },
            ],
        })
        expect(asNodes[1]).toMatchObject({
            className: beside,
            children: [{ dataset: { kind: 'legal' } }, drawn('Terms')],
        })
        // A button without children shows its label.
        expect(asNodes[7]).toEqual({
            t: 'view',
            field: { type: 'button', label: 'Clear', action: 'reset' },
            children: [{ t: 'text', text: 'Clear' }],
        })
    })

    test('a group of choices has a label and each choice its own', () => {
        const shared = {
            type: 'radio',
            name: 'delivery',
            required: true,
            groupLabel: 'Delivery',
        } as const
        expect(asNodes[4]).toEqual({
            t: 'view',
            id: 'delivery',
            className: `${above} mt-4`,
            children: [
                // Nothing else tells it to a screen reader.
                { t: 'text', className: 'font-bold', text: 'Delivery' },
                {
                    t: 'view',
                    className: 'flex flex-col gap-[0.25em] flex-row',
                    children: [
                        {
                            t: 'view',
                            className: beside,
                            children: [
                                {
                                    t: 'view',
                                    field: {
                                        ...shared,
                                        value: 'Standard',
                                        label: 'Standard',
                                    },
                                },
                                drawn('Standard'),
                            ],
                        },
                        {
                            t: 'view',
                            className: beside,
                            children: [
                                {
                                    t: 'view',
                                    field: {
                                        ...shared,
                                        value: 'fast',
                                        label: 'Express',
                                        checked: true,
                                    },
                                },
                                drawn('Express'),
                            ],
                        },
                    ],
                },
            ],
        })
    })

    test('without a label, a field is a single box', () => {
        const place = { id: 'city', lang: 'de', className: 'w-40' }
        const field = { type: 'text', name: 'city', label: 'City' } as const
        expect(formField({ ...field, ...place, hideLabel: true })).toEqual({
            t: 'view',
            ...place,
            field,
        })
        expect(
            formField({
                ...field,
                ...place,
                hideLabel: true,
                classNames: { root: 'mt-4', label: 'font-bold' },
            }),
        ).toEqual({
            t: 'view',
            id: 'city',
            lang: 'de',
            className: `${above} mt-4`,
            children: [{ t: 'view', className: 'w-40', field }],
        })
        const group = {
            type: 'radio',
            name: 'size',
            label: 'Size',
            options: ['S', 'M'],
        } as const
        expect(formField({ ...group, hideLabel: true })).toMatchObject({
            className: 'flex flex-col gap-[0.25em]',
            children: [
                { children: [{ field: { groupLabel: 'Size' } }, drawn('S')] },
                { children: [{ field: { groupLabel: 'Size' } }, drawn('M')] },
            ],
        })
    })

    test('a choice takes only its value and label from an option', () => {
        const group = {
            type: 'radio',
            name: 'size',
            label: 'Size',
            value: 's',
        } as const
        const data = [
            { value: 's', label: 'Small', name: 'other', required: true },
            { value: 'm', label: 'Medium', checked: true, id: 7 },
        ]
        expect(formField({ ...group, options: data })).toEqual(
            formField({
                ...group,
                options: data.map(({ value, label }) => ({ value, label })),
            }),
        )
    })

    test('a group of choices has no other content', () => {
        const group = {
            type: 'radio',
            name: 'size',
            label: 'Size',
            options: ['S', 'M'],
        } as const
        expect(() => formField(group, [text('More')])).toThrow(
            'a group shows its `options` and has no other content',
        )
        const children: Record<string, unknown> = { children: 'More' }
        expect(() =>
            renderToIrSync(onPage(<RadioField {...group} {...children} />)),
        ).toThrow('a group shows its `options`')
        const without: Record<string, unknown> = { children: false }
        expect(
            renderToIrSync(onPage(<RadioField {...group} {...without} />)),
        ).toEqual(renderToIrSync(onPage(<RadioField {...group} />)))
    })

    test('a label stays on the page of its field', async () => {
        // 300 pt: the label and the field need 81 pt.
        const [fits, moves] = await Promise.all(
            ['h-[215pt]', 'h-[225pt]'].map(async (space) => {
                const pdf = await engines.native!.render(below(space))
                const opened = await openPdf(pdf)
                const pages = await Promise.all(
                    Array.from({ length: opened.pageCount }, (_, index) =>
                        opened.getPageContent(index),
                    ),
                )
                opened.close()
                return pages.map((shown) => [
                    shown.text.map((item) => item.text).join(''),
                    shown.fields.length,
                ])
            }),
        )
        expect(fits).toEqual([['Label', 1]])
        expect(moves).toEqual([
            ['', 0],
            ['Label', 1],
        ])
    })

    test('names from HTML are explained', async () => {
        const habits: readonly (readonly [object, string])[] = [
            [
                { type: 'text', defaultValue: 'A' },
                '<TextField>: use `value` instead of `defaultValue`',
            ],
            [
                { type: 'text', disabled: true },
                '<TextField>: use `readOnly` instead of `disabled`',
            ],
            [
                { type: 'checkbox', defaultChecked: true },
                '<CheckboxField>: use `checked` instead of `defaultChecked`',
            ],
            [
                { type: 'radio', options: ['A'], defaultValue: 'A' },
                '<RadioField>: use `value` instead of `defaultValue`',
            ],
            [
                { type: 'select', options: ['A'], multiple: true },
                '<SelectField>: `multiple` is for a <ListField>',
            ],
            [
                { type: 'list', options: ['A'], value: 'A' },
                '<ListField>: use `values` instead of `value`',
            ],
            [
                { type: 'list', options: ['A'], defaultValue: ['A'] },
                '<ListField>: use `values` instead of `defaultValue`',
            ],
            [
                { type: 'radio', options: ['A'], value: 'B' },
                '<RadioField>: no option has the value "B"',
            ],
            [
                { type: 'radio', options: ['A'], checked: true },
                '`checked` is for a single choice',
            ],
            [
                { type: 'radio', options: [] },
                '<RadioField>: `options` needs at least one choice',
            ],
            [
                {
                    type: 'radio',
                    options: ['A'],
                    label: undefined,
                    hideLabel: true,
                },
                '<RadioField>: `label` is missing',
            ],
            [
                { type: 'radio' },
                'a choice needs its `value`; for a whole group, set `options`',
            ],
        ]
        for (const [props, expected] of habits) {
            const field = { name: 'a', label: 'A', ...props }
            expect(() =>
                formField(field as Parameters<typeof formField>[0]),
            ).toThrow(expected)
        }
        // The error of a component says where it is.
        const habit: Record<string, unknown> = { defaultValue: 'A' }
        const failure = await settle(
            render(onPage(<TextField name="a" label="A" {...habit} />)),
        )
        expect(failure).toMatchObject({ code: 'INVALID_DOCUMENT' })
        const undefinedValue: Record<string, unknown> = {
            defaultValue: undefined,
        }
        expect(
            formField({
                type: 'text',
                name: 'a',
                label: 'A',
                ...undefinedValue,
            }),
        ).toEqual(formField({ type: 'text', name: 'a', label: 'A' }))
    })

    test('a button without a name works in both engines', async () => {
        const button = <ButtonField label="Clear" action="reset" />
        const [native, wasm] = await Promise.all([
            engines.native!.render(onPage([button, button])),
            engines.wasm!.render(onPage([button, button])),
        ])
        expect(same(native, wasm)).toBe(true)
        const names = new TextDecoder('latin1').decode(native)
        expect(names).toContain('(button-1)')
        expect(names).toContain('(button-2)')
    })

    test('`rows` without `multiline` gives a warning', async () => {
        const engine = await createEngine({ backend: 'native' })
        const { warnings } = await engine.renderDetailed(
            onPage(<TextField name="a" label="A" rows={3} />),
        )
        expect(warnings).toHaveLength(1)
        expect(warnings[0]).toMatchObject({ code: 'NO_EFFECT' })
        expect(warnings[0]?.message).toContain('`rows` needs `multiline`')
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
            ['delivery', 'Standard', 'radio', 'fast'],
            ['delivery', 'Express', 'radio', 'fast'],
            ['country', 'Country', 'select', 'DE'],
            ['topics', 'Topics', 'select', 'A\nC'],
        ])
        expect(fields[0]).toMatchObject({ multiline: true })
        expect(fields[2]).toMatchObject({ exportValue: 'invoice' })
        expect(fields[6]?.options).toEqual([
            { value: 'DE', label: 'Germany' },
            { value: 'Austria', label: 'Austria' },
        ])
        expect(fields[7]).toMatchObject({ list: true, multiple: true })
    })

    test('keep what was filled in with the viewer', async () => {
        const opened = await openPdf(
            await engines.native!.render(onPage(everyField)),
        )
        const formValues = {
            note: 'Three',
            terms: '',
            pay: 'debit',
            delivery: 'Standard',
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
                            <TextField name="a" label="A" hideLabel />
                            <TextField
                                name="b"
                                label="B"
                                hideLabel
                                className="h-10"
                            />
                        </View>
                        <CheckboxField
                            name="c"
                            label="C"
                            className="size-[40px]"
                            classNames={{ root: 'mt-[20px]' }}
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
