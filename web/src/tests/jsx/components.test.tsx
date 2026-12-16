import { describe, expect, test } from 'bun:test'
import {
    Cell,
    Document,
    Image,
    IR_VERSION,
    Keep,
    Page,
    PageBreak,
    RentnerPdfError,
    renderToIrSync,
    Row,
    Table,
    Text,
    View,
} from '../../index.ts'
import { jsx } from '../../jsx-runtime.ts'

const logo = new Uint8Array([0x89, 0x50, 0x4e, 0x47])

describe('Image, PageBreak and Keep', () => {
    test('evaluate to the same IR as the factories', () => {
        const ir = renderToIrSync(
            <Document>
                <Page>
                    <Image src={logo} alt="Logo" className="w-32" />
                    <PageBreak />
                    <Keep withNext className="mt-4">
                        <Text>Heading</Text>
                        <View>
                            <Image src={logo} style={{ objectFit: 'cover' }} />
                        </View>
                    </Keep>
                </Page>
            </Document>,
        )
        expect(ir).toEqual({
            v: IR_VERSION,
            pages: [
                {
                    children: [
                        {
                            t: 'image',
                            src: logo,
                            alt: 'Logo',
                            className: 'w-32',
                        },
                        { t: 'view', className: 'break-after-page' },
                        {
                            t: 'view',
                            className:
                                'break-inside-avoid break-after-avoid mt-4',
                            children: [
                                { t: 'text', text: 'Heading' },
                                {
                                    t: 'view',
                                    children: [
                                        {
                                            t: 'image',
                                            src: logo,
                                            style: { objectFit: 'cover' },
                                        },
                                    ],
                                },
                            ],
                        },
                    ],
                },
            ],
        })
    })

    test('data attributes become the dataset of a node', () => {
        const { pages } = renderToIrSync(
            <Document>
                <Page>
                    <View id="lines" dataset={{ line: 1 }} data-line={2}>
                        <Text data-line-id="a" data-empty={undefined}>
                            A
                        </Text>
                    </View>
                    <Table columns={[{ width: '1fr' }]}>
                        <Row data-line={3}>
                            <Cell data-field="price">1,00</Cell>
                        </Row>
                    </Table>
                </Page>
            </Document>,
        )
        expect(pages[0]!.children).toMatchObject([
            {
                id: 'lines',
                dataset: { line: '2' },
                children: [{ dataset: { lineId: 'a' } }],
            },
            {
                children: [
                    {
                        dataset: { line: '3' },
                        children: [{ dataset: { field: 'price' } }],
                    },
                ],
            },
        ])
    })

    test('Image and PageBreak take no children', () => {
        for (const element of [
            jsx(Image, { src: logo, children: 'caption' } as never),
            jsx(PageBreak, { children: <Text>x</Text> }),
        ]) {
            const error = (() => {
                try {
                    renderToIrSync(
                        <Document>
                            <Page>{element}</Page>
                        </Document>,
                    )
                } catch (caught) {
                    return caught
                }
                throw new Error('expected an error')
            })()
            expect(error).toBeInstanceOf(RentnerPdfError)
            expect(error).toHaveProperty('code', 'INVALID_DOCUMENT')
            expect((error as Error).message).toContain('has no children')
        }
    })

    test('whitespace around an image is ignored', () => {
        const ir = renderToIrSync(
            <Document>
                <Page>
                    {/* @ts-expect-error Untyped callers can supply whitespace children. */}
                    <Image src={logo}> </Image>
                </Page>
            </Document>,
        )
        expect(ir.pages[0]?.children).toEqual([{ t: 'image', src: logo }])
    })
})
