// Phase 6a through the public API: `dir` on every authoring path, missing
// glyph warnings and strict errors, color emoji and variable fonts.
import { describe, expect, test } from 'bun:test'
import {
    cell,
    createEngine,
    Document,
    document,
    type DocumentInput,
    Page,
    page,
    RentnerPdfError,
    row,
    table,
    Text,
    text,
    View,
    view,
} from '../../index.ts'
import { fixture, notoSans } from '../fixtures.ts'

const hebrew = fixture('fonts/NotoSansHebrew-Regular.ttf')
const emoji = fixture('fonts/NotoColorEmoji-COLRv1-Subset.ttf')
const variable = fixture('fonts/OpenSans-Variable-Subset.ttf')

describe('dir', () => {
    test('the factories copy it to the IR', () => {
        const ir = document({ dir: 'rtl', lang: 'he' }, [
            page({}, [
                view({ dir: 'ltr' }, [text({ dir: 'auto' }, 'x')]),
                table({ dir: 'rtl' }, [row({}, [cell({ dir: 'ltr' }, 'y')])]),
            ]),
        ])
        expect(ir.meta).toEqual({ dir: 'rtl', lang: 'he' })
        const [box, grid] = ir.pages[0]?.children ?? []
        expect(box).toMatchObject({
            t: 'view',
            dir: 'ltr',
            children: [{ t: 'text', dir: 'auto' }],
        })
        expect(grid).toMatchObject({
            t: 'table',
            dir: 'rtl',
            children: [{ t: 'row', children: [{ t: 'cell', dir: 'ltr' }] }],
        })
    })

    test('JSX and the IR render the same right-to-left document', async () => {
        const engine = await createEngine({ fonts: [notoSans, hebrew] })
        const jsx = await engine.render(
            <Document dir="rtl">
                <Page className="p-page">
                    <View className="flex flex-row gap-2">
                        <Text className="ps-4">שלום</Text>
                        <Text dir="ltr">Hello</Text>
                    </View>
                </Page>
            </Document>,
        )
        const ir: DocumentInput = {
            meta: { dir: 'rtl' },
            pages: [
                {
                    className: 'p-page',
                    children: [
                        {
                            t: 'view',
                            className: 'flex flex-row gap-2',
                            children: [
                                { t: 'text', className: 'ps-4', text: 'שלום' },
                                { t: 'text', dir: 'ltr', text: 'Hello' },
                            ],
                        },
                    ],
                },
            ],
        }
        expect(Buffer.compare(jsx, await engine.render(ir))).toBe(0)
    })
})

describe('missing glyphs', () => {
    const uncovered: DocumentInput = {
        pages: [{ children: [{ t: 'text', text: 'Hallo 日本' }] }],
    }

    test('are a MISSING_GLYPH warning with the node path', async () => {
        const engine = await createEngine({ fonts: [notoSans] })
        const { warnings } = await engine.renderDetailed(uncovered)
        expect(warnings).toEqual([
            expect.objectContaining({
                code: 'MISSING_GLYPH',
                path: 'pages[0].children[0]',
            }),
        ])
        expect(warnings[0]?.message).toContain('U+65E5')
    })

    test('fail strict renders with FONT_NOT_FOUND', async () => {
        const engine = await createEngine({ fonts: [notoSans], strict: true })
        let error: unknown
        try {
            engine.renderSync(uncovered)
        } catch (caught) {
            error = caught
        }
        expect(error).toBeInstanceOf(RentnerPdfError)
        expect(error).toMatchObject({
            code: 'FONT_NOT_FOUND',
            warning: 'MISSING_GLYPH',
            path: 'pages[0].children[0]',
        })
    })
})

describe('color and variable fonts', () => {
    test('emoji fall back to the color font without warnings', async () => {
        const engine = await createEngine({ fonts: [notoSans, emoji] })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Text>Launch 🚀 👩‍💻 🇩🇪</Text>
                </Page>
            </Document>,
        )
        expect(result.warnings).toEqual([])
        expect(new TextDecoder('latin1').decode(result.pdf)).toContain('/Type3')
    })

    test('one variable font file renders several weights and widths', async () => {
        const engine = await createEngine({ fonts: [variable] })
        const result = await engine.renderDetailed(
            <Document>
                <Page>
                    <Text className="font-light">Light</Text>
                    <Text className="font-bold font-stretch-condensed">
                        Bold Condensed
                    </Text>
                    <Text style={{ fontVariationSettings: "'wght' 650" }}>
                        Settings
                    </Text>
                </Page>
            </Document>,
        )
        expect(result.warnings).toEqual([])
        const pdf = new TextDecoder('latin1').decode(result.pdf)
        // Three instances of the one registered font, each its own subset.
        expect(pdf.match(/\/FontFile2/g)).toHaveLength(3)
    })
})
