import { describe, expect, test } from 'bun:test'
import {
    Document,
    Image,
    IR_VERSION,
    Keep,
    Page,
    PageBreak,
    RentnerPdfError,
    renderToIrSync,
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

    test('Image and PageBreak take no children', () => {
        for (const element of [
            jsx(Image, { src: logo, children: 'caption' } as never),
            jsx(PageBreak, { children: <Text>x</Text> } as never),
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
