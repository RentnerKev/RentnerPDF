import { describe, expect, test } from 'bun:test'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync } from 'node:fs'
import { fileURLToPath } from 'node:url'

type StandardFontSources = {
    readonly repository: string
    readonly commit: string
    readonly files: readonly {
        readonly name: string
        readonly url: string
        readonly sha256: string
    }[]
}

const directory = new URL('../../fonts/', import.meta.url)
function text(url: URL): string {
    return readFileSync(url, 'utf8')
}
const manifest = JSON.parse(
    text(new URL('foxit-sources.json', directory)),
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
        const worker = text(
            new URL('../../viewer/worker-assets.ts', import.meta.url),
        )
        const requested = [
            ...worker.matchAll(/'\.\.\/\.\.\/fonts\/(\w+\.pfb)'/g),
        ].map(([, name]) => name!)
        expect(slots).toHaveLength(14)
        expect(requested).toEqual(slots)
    })

    // Apps copy dist/fonts file by file into their static files, as the
    // asset plugin of the TanStack Start recipe does, so it has no folders.
    test('ship as files next to the default fonts', () => {
        const entries = readdirSync(fileURLToPath(directory), {
            withFileTypes: true,
        })
        expect(entries.filter((entry) => !entry.isFile())).toEqual([])
        expect(entries.map((entry) => entry.name)).toEqual(
            expect.arrayContaining([...slots, 'LICENSE_FOXIT']),
        )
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
