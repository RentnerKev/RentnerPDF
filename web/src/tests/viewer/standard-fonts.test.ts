import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'

type StandardFontSources = {
    readonly repository: string
    readonly commit: string
    readonly files: readonly {
        readonly name: string
        readonly url: string
        readonly sha256: string
    }[]
}

const directory = new URL('../../fonts/standard/', import.meta.url)
const text = (url: URL): string => readFileSync(url, 'utf8')
const manifest = JSON.parse(
    text(new URL('sources.json', directory)),
) as StandardFontSources

/** The files in the slot order of the Rust viewer. */
const slots = [
    ...text(
        new URL(
            '../../../../core/src/viewer/standard_fonts.rs',
            import.meta.url,
        ),
    )
        .split('pub const STANDARD_FONT_FILES')[1]!
        .split('];')[0]!
        .matchAll(/"(\w+\.pfb)"/g),
].map(([, name]) => name!)

describe('standard font substitutes', () => {
    test('the worker requests them in the slot order of the viewer', () => {
        const worker = text(new URL('../../viewer/worker.ts', import.meta.url))
        const requested = [
            ...worker.matchAll(/'\.\.\/\.\.\/fonts\/standard\/(\w+\.pfb)'/g),
        ].map(([, name]) => name!)
        expect(slots).toHaveLength(14)
        expect(requested).toEqual(slots)
    })

    test('ship with their license and sources', () => {
        expect(manifest.files.map((file) => file.name)).toEqual([
            ...slots,
            'LICENSE_FOXIT',
        ])
    })

    for (const file of manifest.files) {
        test(`${file.name} matches its pinned upstream file`, () => {
            expect(file.url).toBe(
                `https://raw.githubusercontent.com/LaurenzV/hayro/${manifest.commit}/hayro-font/assets/${file.name}`,
            )
            expect(
                createHash('sha256')
                    .update(readFileSync(new URL(file.name, directory)))
                    .digest('hex'),
            ).toBe(file.sha256)
        })
    }
})
