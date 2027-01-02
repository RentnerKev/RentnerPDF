import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { createEngine, type DocumentInput } from '../../index.ts'
import { defaultFontFiles } from '../../engine/default-font-urls.ts'
import { readFontFile } from '../../engine/default-fonts.ts'
import { pdfText } from '../fixtures.ts'
import { settle } from '../settle.ts'

type PinnedFile = {
    readonly name: string
    readonly url: string
    readonly sha256: string
}

type FontSources = {
    readonly commit: string
    readonly files: readonly PinnedFile[]
    /** Test fonts cut from pinned upstream files (fixtures only). */
    readonly subsets?: readonly {
        readonly name: string
        readonly source: { readonly url: string; readonly sha256: string }
        readonly license: string
        readonly sha256: string
    }[]
    /** License files of other upstream repositories (fixtures only). */
    readonly licenses?: readonly PinnedFile[]
}

/** A raw file URL at a full commit hash of a public repository. */
const pinnedUrl =
    /^https:\/\/raw\.githubusercontent\.com\/[\w.-]+\/[\w.-]+\/[0-9a-f]{40}\//

function digest(url: URL): string {
    return createHash('sha256').update(read(url)).digest('hex')
}

function read(url: URL): Uint8Array {
    return new Uint8Array(readFileSync(url))
}
const bundled = new URL('../../fonts/', import.meta.url)
const fixtures = new URL('../../../../fixtures/fonts/', import.meta.url)
function sources(directory: URL): FontSources {
    return JSON.parse(
        new TextDecoder().decode(read(new URL('sources.json', directory))),
    ) as FontSources
}

const hello: DocumentInput = {
    pages: [{ children: [{ t: 'text', text: 'Hello, world!' }] }],
}

test('a font file that takes too long fails', async () => {
    const reason = new Error('too late')
    const url = new URL('http://localhost/font.ttf')
    expect(await settle(readFontFile(url, AbortSignal.abort(reason)))).toBe(
        reason,
    )
})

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
                expect(digest(new URL(file.name, directory))).toBe(file.sha256)
            })
        }
    }

    const manifest = sources(fixtures)
    const licenses = new Set([
        ...manifest.files.map((file) => file.name),
        ...(manifest.licenses ?? []).map((file) => file.name),
    ])
    for (const subset of manifest.subsets ?? []) {
        test(`${subset.name} is a pinned subset with its license`, () => {
            expect(subset.source.url).toMatch(pinnedUrl)
            expect(subset.source.sha256).toMatch(/^[0-9a-f]{64}$/)
            expect(licenses.has(subset.license)).toBe(true)
            expect(digest(new URL(subset.name, fixtures))).toBe(subset.sha256)
        })
    }
    for (const license of manifest.licenses ?? []) {
        test(`${license.name} matches its pinned upstream file`, () => {
            expect(license.url).toMatch(pinnedUrl)
            expect(digest(new URL(license.name, fixtures))).toBe(license.sha256)
        })
    }
})
