import { describe, expect, test } from 'bun:test'
import {
    Cell,
    cell,
    Document,
    document,
    marker,
    Marker,
    Page,
    page,
    PageNumber,
    pageNumber,
    renderToIr,
    renderToIrSync,
    Row,
    Table,
    Text,
    text,
    TotalPages,
    totalPages,
    View,
    view,
} from '../../index.ts'

const logo = new Uint8Array([0x89, 0x50, 0x4e, 0x47])

async function Customer() {
    const name = await Promise.resolve('ACME GmbH')
    return <Text>{name}</Text>
}

describe('page templates', () => {
    test('header, footer, variants and numbering become IR fields', () => {
        const ir = renderToIrSync(
            <Document>
                <Page
                    numbering={{ start: 3, format: 'lower-roman' }}
                    header={<Text className="text-xs">Report</Text>}
                    footer={
                        <Text className="text-right">
                            Page <PageNumber /> of <TotalPages />
                        </Text>
                    }
                    first={{ header: null, letterhead: { src: logo } }}
                    last={{
                        footer: <Text>Thank you</Text>,
                        letterhead: null,
                    }}
                >
                    <Text>Body</Text>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]).toEqual({
            numbering: { start: 3, format: 'lower-roman' },
            header: { t: 'text', text: 'Report', className: 'text-xs' },
            footer: {
                t: 'text',
                className: 'text-right',
                text: [
                    'Page ',
                    { t: 'pageNumber' },
                    ' of ',
                    { t: 'totalPages' },
                ],
            },
            first: { header: null, letterhead: { src: logo } },
            last: {
                footer: { t: 'text', text: 'Thank you' },
                letterhead: null,
            },
            children: [{ t: 'text', text: 'Body' }],
        })
    })

    test('the JSX IR equals the factory IR', () => {
        const jsx = renderToIrSync(
            <Document>
                <Page
                    footer={
                        <Text>
                            <PageNumber format="upper-roman" />/
                            <TotalPages scope="section" />
                        </Text>
                    }
                    odd={{ header: <Text>Odd</Text> }}
                >
                    <Text marker="chapter" role="h1">
                        Results
                    </Text>
                    <View marker={{ name: 'customer', value: 'ACME' }} />
                </Page>
            </Document>,
        )
        const factories = document({}, [
            page(
                {
                    footer: text([
                        pageNumber({ format: 'upper-roman' }),
                        '/',
                        totalPages({ scope: 'section' }),
                    ]),
                    odd: { header: text('Odd') },
                },
                [
                    text({ marker: 'chapter', role: 'h1' }, 'Results'),
                    view({ marker: { name: 'customer', value: 'ACME' } }),
                ],
            ),
        ])
        expect(jsx).toEqual(factories)
        expect(factories.pages[0]?.children?.[0]).toEqual({
            t: 'text',
            text: 'Results',
            role: 'h1',
            markers: [{ name: 'chapter' }],
        })
    })

    test('several header elements are wrapped in a view', () => {
        const ir = renderToIrSync(
            <Document>
                <Page
                    header={
                        <>
                            <Text>Left</Text>
                            <Text>Right</Text>
                        </>
                    }
                    last={{ header: <></> }}
                />
            </Document>,
        )
        expect(ir.pages[0]?.header).toEqual({
            t: 'view',
            children: [
                { t: 'text', text: 'Left' },
                { t: 'text', text: 'Right' },
            ],
        })
        // An empty variant header removes the template's header.
        expect(ir.pages[0]?.last).toEqual({ header: null })
    })

    test('async components render in headers and footers', async () => {
        const ir = await renderToIr(
            <Document>
                <Page header={<Customer />} first={{ footer: <Customer /> }} />
            </Document>,
        )
        expect(ir.pages[0]?.header).toEqual({ t: 'text', text: 'ACME GmbH' })
        expect(ir.pages[0]?.first?.footer).toEqual({
            t: 'text',
            text: 'ACME GmbH',
        })
    })

    test('markers and placeholders in cells and texts', () => {
        expect(
            text(['Kunde: ', marker({ name: 'customer', select: 'last' }), 1]),
        ).toEqual({
            t: 'text',
            text: [
                'Kunde: ',
                { t: 'marker', name: 'customer', select: 'last' },
                '1',
            ],
        })
        expect(text(['Plain ', 2, ' text'])).toEqual({
            t: 'text',
            text: 'Plain 2 text',
        })
        expect(cell({}, ['Page ', pageNumber()])).toEqual({
            t: 'cell',
            children: [{ t: 'text', text: ['Page ', { t: 'pageNumber' }] }],
        })
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Table>
                        <Row header>
                            <Cell>
                                Page <PageNumber />
                            </Cell>
                        </Row>
                    </Table>
                    <Text marker={['chapter', { name: 'part', value: 'A' }]}>
                        Kapitel <Marker name="part" select="start" />
                    </Text>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]?.children).toEqual([
            {
                t: 'table',
                children: [
                    {
                        t: 'row',
                        header: true,
                        children: [
                            {
                                t: 'cell',
                                children: [
                                    {
                                        t: 'text',
                                        text: ['Page ', { t: 'pageNumber' }],
                                    },
                                ],
                            },
                        ],
                    },
                ],
            },
            {
                t: 'text',
                text: [
                    'Kapitel ',
                    { t: 'marker', name: 'part', select: 'start' },
                ],
                markers: [{ name: 'chapter' }, { name: 'part', value: 'A' }],
            },
        ])
    })

    test('placeholders outside Text fail with their source', () => {
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page>
                        <View>
                            <PageNumber />
                        </View>
                    </Page>
                </Document>,
            ),
        ).toThrow('<PageNumber> must be inside <Text>; found it in <View>')
        expect(() =>
            renderToIrSync(
                <Document>
                    <Page footer="Page 1" />
                </Document>,
            ),
        ).toThrow('Text must be inside <Text>: found "Page 1" in <Page>')
    })
})
