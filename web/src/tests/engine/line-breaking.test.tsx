// Hyphenation, justification and the wrap styles through the public API:
// classes and typed `style`, the `NO_EFFECT` warning for `hyphens-auto`
// without patterns, and the same bytes from both backends.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type DocumentInput,
    Page,
    renderToIr,
    Text,
    View,
} from '../../index.ts'
import { same } from '../same-bytes.ts'

const words =
    'Die Zahlungserinnerung betrifft Rechnungsbeträge aus Lieferungen und Leistungen des Abrechnungszeitraums.'

/** A paragraph in a 155 pt wide box; `lang: null` leaves the document without a language. */
function paragraph(
    text: Record<string, unknown>,
    lang: string | null = 'de-DE',
): DocumentInput {
    return {
        ...(lang === null ? {} : { meta: { lang } }),
        pages: [
            {
                className: 'px-[220pt]',
                children: [{ t: 'text', text: words, ...text }],
            },
        ],
    }
}

/** A paragraph in an item with margins, in a 155 pt wide column. */
function columnItem(column: string, item: string) {
    return (
        <Document>
            <Page className="text-[8pt]">
                <View className={`flex flex-col w-[155pt] ${column}`}>
                    <View className={`ml-[20pt] mr-[35pt] ${item}`}>
                        <Text>{words}</Text>
                    </View>
                    <Text className="self-stretch">Below</Text>
                </View>
            </Page>
        </Document>
    )
}

describe('line breaking', () => {
    test('JSX carries the document hyphenation options into IR', async () => {
        const hyphenation = {
            minWord: 0,
            minBefore: 2,
            minAfter: 3,
            exceptions: ['off\u00adice'],
        } as const
        const ir = await renderToIr(
            <Document lang="en" hyphenation={hyphenation}>
                <Page />
            </Document>,
        )
        expect(ir.meta).toEqual({ lang: 'en' })
        expect(ir.hyphenation).toEqual(hyphenation)
    })

    test('classes and typed style give the same PDF', async () => {
        const engine = await createEngine()
        const cases = [
            [
                'hyphens-auto text-justify text-pretty',
                {
                    hyphens: 'auto',
                    textAlign: 'justify',
                    textWrapStyle: 'pretty',
                },
            ],
            ['text-balance', { textWrapStyle: 'balance' }],
            ['hyphens-none', { hyphens: 'none' }],
        ] as const
        const results = await Promise.all(
            cases.map(async ([className, style]) => ({
                fromClasses: await engine.renderDetailed(
                    paragraph({ className }),
                ),
                fromStyle: await engine.render(paragraph({ style })),
            })),
        )
        for (const { fromClasses, fromStyle } of results) {
            expect(fromClasses.warnings).toEqual([])
            expect(same(fromClasses.pdf, fromStyle)).toBe(true)
        }
        const plain = await engine.render(paragraph({}))
        const hyphenated = await engine.render(
            paragraph({ className: 'hyphens-auto text-justify' }),
        )
        expect(same(plain, hyphenated)).toBe(false)
    })

    test('hyphens-auto without patterns warns NO_EFFECT, also in strict mode', async () => {
        const engine = await createEngine({ strict: true })
        const missing = await engine.renderDetailed(
            paragraph({ className: 'hyphens-auto' }, null),
        )
        expect(missing.warnings).toEqual([
            {
                code: 'NO_EFFECT',
                message: expect.stringContaining('needs a language'),
                path: 'pages[0].children[0]',
            },
        ])
        const unsupported = await engine.renderDetailed(
            paragraph({ className: 'hyphens-auto' }, 'ja'),
        )
        expect(unsupported.warnings).toEqual([
            {
                code: 'NO_EFFECT',
                message: expect.stringContaining('de, en, es, fr, it'),
                path: 'pages[0].children[0]',
            },
        ])
        const tagged = await engine.renderDetailed(
            paragraph({ className: 'hyphens-auto', lang: 'en-GB' }, 'ja'),
        )
        expect(tagged.warnings).toEqual([])
    })

    test.each(['native', 'wasm'] as const)(
        'text wraps between the margins of an item in a column (%s)',
        async (backend) => {
            const engine = await createEngine({ backend })
            const pdfs = await Promise.all(
                [
                    columnItem('', 'w-[100pt]'),
                    columnItem('', 'w-fit'),
                    columnItem('', 'self-start'),
                    columnItem('items-start', ''),
                    columnItem('items-end', ''),
                ].map((element) => engine.render(element)),
            )
            const expected = pdfs[0]!
            expect(pdfs.map((pdf) => same(pdf, expected))).toEqual(
                pdfs.map(() => true),
            )
        },
    )

    test('the WebAssembly backend breaks lines byte-identically', async () => {
        const [native, wasm] = await Promise.all([
            createEngine({ backend: 'native' }),
            createEngine({ backend: 'wasm' }),
        ])
        const element = (
            <Document lang="de-DE">
                <Page size="A5" className="p-[10mm] text-[9pt]">
                    <View className="grid grid-cols-2 gap-4">
                        <Text className="hyphens-auto text-justify">
                            {words}
                        </Text>
                        <Text className="text-pretty" lang="en-GB">
                            The quarterly documentation summarizes international
                            transportation agreements and responsibilities.
                        </Text>
                        <Text className="text-balance font-bold">
                            Bericht über die Prüfung des Jahresabschlusses
                        </Text>
                        <Text>
                            {'Rechnungs\u00ADbetrag Liefer\u00ADbedingung'}
                        </Text>
                    </View>
                </Page>
            </Document>
        )
        expect(
            same(await native.render(element), await wasm.render(element)),
        ).toBe(true)
    })
})
