import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createEngine, type DocumentInput } from '../../index.ts'
import { defaultFontFiles } from '../../engine/default-fonts.ts'

type FontSources = {
    readonly commit: string
    readonly files: readonly {
        readonly name: string
        readonly url: string
        readonly sha256: string
    }[]
}

const read = (url: URL): Uint8Array => new Uint8Array(readFileSync(url))
const bundled = new URL('../../fonts/', import.meta.url)
const fixtures = new URL('../../../../fixtures/fonts/', import.meta.url)
const sources = (directory: URL): FontSources =>
    JSON.parse(
        new TextDecoder().decode(read(new URL('sources.json', directory))),
    ) as FontSources

const hello: DocumentInput = {
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}
const pdfText = (pdf: Uint8Array): string =>
    new TextDecoder('latin1').decode(pdf)

describe('default font', () => {
    test('renders text without user fonts with the bundled Noto Sans', async () => {
        const engine = await createEngine()
        const pdf = await engine.render(hello)
        expect(pdfText(pdf)).toMatch(
            /\/BaseFont\s*\/[A-Z]{6}\+NotoSans-Regular/,
        )
    })

    test('can be turned off', async () => {
        const engine = await createEngine({ defaultFont: false })
        expect(() => engine.renderSync(hello)).toThrow(
            expect.objectContaining({ code: 'FONT_NOT_FOUND' }),
        )
    })

    test('backs up user fonts for characters they lack', async () => {
        // Noto Sans Hebrew has no Latin letters; they fall back to Noto Sans.
        const hebrew = read(new URL('NotoSansHebrew-Regular.ttf', fixtures))
        const engine = await createEngine({ fonts: [hebrew] })
        const text = pdfText(
            engine.renderSync({
                pages: [{ children: [{ t: 'text', text: 'Hello שלום' }] }],
            }),
        )
        expect(text).toMatch(/\+NotoSansHebrew-Regular/)
        expect(text).toMatch(/\+NotoSans-Regular/)
    })
})

describe('font files', () => {
    test('the bundled family is listed with its license', () => {
        const names = sources(bundled).files.map((file) => file.name)
        expect(names).toEqual([...defaultFontFiles, 'OFL.txt'])
    })

    for (const directory of [bundled, fixtures]) {
        const manifest = sources(directory)
        for (const file of manifest.files) {
            test(`${file.name} matches its pinned upstream file`, () => {
                expect(file.url).toStartWith(
                    `https://raw.githubusercontent.com/notofonts/notofonts.github.io/${manifest.commit}/`,
                )
                const digest = createHash('sha256')
                    .update(read(new URL(file.name, directory)))
                    .digest('hex')
                expect(digest).toBe(file.sha256)
            })
        }
    }
})
