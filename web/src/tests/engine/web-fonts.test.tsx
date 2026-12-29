// WOFF2 and WOFF files as fonts: the PDFs are the same as with the fonts
// that they pack, on every backend. The WOFF2 files have the sizes that font
// tools write, which move the glyphs before they pack them.
import { describe, expect, test } from 'bun:test'
import {
    createEngine,
    Document,
    type Engine,
    type EngineOptions,
    Page,
    Text,
} from '../../index.ts'
import { withCharacters } from '../fonts/characters.ts'
import { renamed } from '../fonts/names.ts'
import { woff } from '../fonts/woff.ts'
import { woff2 } from '../fonts/woff2.ts'
import { fixture, notoSans, pdfText } from '../fixtures.ts'
import { same } from '../same-bytes.ts'

const backends = ['native', 'wasm'] as const
const latin = 'Sphinx of black quartz, judge my vow: 0123456789 “Äß” – €'

/** Fonts with every kind of outlines and text that they cover. */
const fonts: readonly (readonly [string, string])[] = [
    ['fonts/NotoSansHebrew-Regular.ttf', 'שלום עולם'],
    ['fonts/NotoNaskhArabic-Regular.ttf', 'مرحبا بالعالم'],
    ['fonts/NotoSansDevanagari-Subset.ttf', 'नमस्ते दुनिया'],
    ['fonts/NotoSansThai-Regular.ttf', 'สวัสดีชาวโลก'],
    ['fonts/OpenSans-Variable-Subset.ttf', 'Open Sans variable 0123'],
    ['fonts/NotoColorEmoji-COLRv1-Subset.ttf', '😀🎉'],
    ['fonts/NotoColorEmoji-CBDT-Subset.ttf', '😀🎉'],
    ['fonts/NotoEmoji-sbix-Subset.ttf', '😀🎉'],
    ['fonts/NotoSansSC-Subset.otf', '你好世界'],
    ['fonts/NotoSansCJKjp-Subset.otf', '漢字'],
    ['fonts/fontations/cantarell_vf_trimmed.ttf', 'AB x'],
    ['fonts/fontations/noto_serif_display_trimmed.ttf', 'AB x'],
    ['fonts/shaping/Bengali.ttf', 'বাংলা'],
    ['fonts/shaping/Hangul.ttf', '한국어'],
    ['fonts/shaping/Khmer.ttf', 'ខ្មែរ'],
    ['fonts/shaping/Myanmar.ttf', 'မြန်မာ'],
]

/** The text in two weights, which are instances of variable fonts. */
function sample(text: string) {
    return (
        <Document creationDate="2026-01-02T03:04:05Z">
            <Page className="p-page">
                <Text>{text}</Text>
                <Text className="text-xl font-bold">{text}</Text>
            </Page>
        </Document>
    )
}

/** The files of a family whose names have the weight in them. */
const exampleFiles = [
    renamed(notoSans, {
        family: 'Example',
        postScript: 'Example-Regular',
        weight: 400,
    }),
    renamed(notoSans, {
        family: 'Example SemiBold',
        postScript: 'Example-SemiBold',
        weight: 600,
    }),
]

/** The PostScript name of the font that a line with these classes embeds. */
async function embeddedFont(engine: Engine, className: string) {
    const { pdf, warnings } = await engine.renderDetailed(
        <Document>
            <Page>
                <Text className={className}>Total</Text>
            </Page>
        </Document>,
    )
    expect(warnings).toEqual([])
    return /\/FontName\/[A-Z]{6}\+([\w-]+)/.exec(pdfText(pdf))?.[1]
}

async function rendered(options: EngineOptions, text: string) {
    const engine = await createEngine(options)
    try {
        return await engine.renderDetailed(sample(text))
    } finally {
        await engine.close()
    }
}

function codeOf(range: string): (code: number) => boolean {
    const [first = 0, last = first] = Array.from(range, (character) =>
        character.codePointAt(0),
    )
    return (code) => code >= first && code <= last
}

for (const backend of backends) {
    describe(`web fonts on the ${backend} engine`, () => {
        test.each([...fonts, ['Noto Sans', latin] as const])(
            '%s gives the same PDF as WOFF2 and WOFF',
            async (path, text) => {
                const font = path === 'Noto Sans' ? notoSans : fixture(path)
                const plain = await rendered({ backend, fonts: [font] }, text)
                for (const packed of [
                    woff2(font),
                    woff2(font, { transform: false }),
                    woff(font),
                ]) {
                    // oxlint-disable-next-line no-await-in-loop -- one engine at a time
                    const result = await rendered(
                        { backend, fonts: [packed] },
                        text,
                    )
                    expect(same(result.pdf, plain.pdf)).toBe(true)
                    expect(result.warnings).toEqual(plain.warnings)
                }
            },
        )

        test.each([
            ['TrueType', (font: Uint8Array) => font],
            ['WOFF', woff],
            ['WOFF2', (font: Uint8Array) => woff2(font)],
        ] as const)(
            '%s files that name their weight as a family share one',
            async (_format, pack) => {
                const engine = await createEngine({
                    backend,
                    fonts: exampleFiles.map((font) => pack(font)),
                })
                try {
                    const embedded = await Promise.all(
                        [
                            "font-['Example']",
                            "font-['Example'] font-semibold",
                            "font-['Example_SemiBold']",
                        ].map((className) => embeddedFont(engine, className)),
                    )
                    expect(embedded).toEqual([
                        'Example-Regular',
                        'Example-SemiBold',
                        'Example-SemiBold',
                    ])
                } finally {
                    await engine.close()
                }
            },
        )

        test('files that split the characters of a family work together', async () => {
            const text = 'Příliš žluťoučký kůň úpěl ďábelské ódy'
            const isExtended = codeOf('\u0100\u024f')
            const extended = woff2(withCharacters(notoSans, isExtended))
            const basic = woff2(
                withCharacters(notoSans, (code) => !isExtended(code)),
            )
            const options = { backend, defaultFont: false } as const
            const results = await Promise.all([
                rendered({ ...options, fonts: [basic, extended] }, text),
                rendered({ ...options, fonts: [extended, basic] }, text),
            ])
            for (const { pdf, warnings } of results) {
                expect(warnings).toEqual([])
                expect(pdfText(pdf).match(/\/FontFile2/g)).toHaveLength(2)
            }

            // One file is not enough, and the other one can come later.
            const engine = await createEngine({ ...options, fonts: [basic] })
            const before = await engine.renderDetailed(sample(text))
            expect(before.warnings.map(({ code }) => code)).toContain(
                'MISSING_GLYPH',
            )
            await engine.registerFont(extended)
            const after = await engine.renderDetailed(sample(text))
            expect(after.warnings).toEqual([])
            await engine.close()
        })

        test('a soft hyphen takes its hyphen from the file that has one', async () => {
            const isCyrillic = codeOf('\u0400\u045f')
            const files = [
                woff2(withCharacters(notoSans, isCyrillic)),
                woff2(withCharacters(notoSans, (code) => !isCyrillic(code))),
            ]
            const text = 'перенос\u00adслова'
            const narrow = (
                <Document creationDate="2026-01-02T03:04:05Z">
                    <Page>
                        <Text className="w-[60pt]">{text}</Text>
                    </Page>
                </Document>
            )
            async function embedded(registered: Uint8Array[]) {
                const engine = await createEngine({
                    backend,
                    defaultFont: false,
                    fonts: registered,
                })
                try {
                    const { pdf, warnings } =
                        await engine.renderDetailed(narrow)
                    expect(warnings).toEqual([])
                    return pdfText(pdf).match(/\/FontFile2/g)
                } finally {
                    await engine.close()
                }
            }
            // The letters come from the first file, the hyphen from the second.
            expect(await embedded(files)).toHaveLength(2)
            expect(await embedded(files.slice(0, 1))).toHaveLength(1)
        })

        test('damaged and oversized files fail with a clear error', async () => {
            const packed = woff2(notoSans)
            const engine: Engine = await createEngine({ backend })
            await expect(
                engine.registerFont(packed.subarray(0, 50_000)),
            ).rejects.toMatchObject({
                code: 'UNSUPPORTED_FONT',
                message: 'font 4 is a damaged WOFF2 file',
            })
            await expect(
                engine.registerFont(
                    new TextEncoder().encode('<!doctype html>'),
                ),
            ).rejects.toMatchObject({
                code: 'UNSUPPORTED_FONT',
                message:
                    'font 4 is not a valid TrueType, OpenType, WOFF or WOFF2 font',
            })
            // The failed fonts leave nothing behind.
            const url = `data:font/woff2;base64,${Buffer.from(packed).toString('base64')}`
            await engine.registerFont(url)
            await engine.close()

            await expect(
                createEngine({
                    backend,
                    fonts: [packed],
                    defaultFont: false,
                    limits: { maxFontBytes: packed.length },
                }),
            ).rejects.toMatchObject({
                code: 'LIMIT_EXCEEDED',
                message: expect.stringMatching(
                    /^font 0 has \d+ bytes when it is unpacked, the limit is \d+$/,
                ),
            })
        })
    })
}
