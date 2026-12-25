import { describe, expect, test } from 'bun:test'
import { libraries } from '../../adapters/index.ts'
import type { LibraryId } from '../../adapters/Types/adapter.types.ts'
import { loadAssets } from '../../lib/assets.ts'
import { scenarios } from '../../scenarios/index.ts'

const paths: readonly LibraryId[] = [
    'rentnerpdf-factories',
    'rentnerpdf',
    'rentnerpdf-react',
]

const unavailable = paths
    .map((id) => libraries[id].unavailable?.())
    .find((reason) => reason !== undefined)

// S14 compares the authoring paths on the same documents: the factories, the
// own JSX runtime and React must render byte-identical PDFs, so the timings
// differ only in how the document is written.
describe('S14 authoring paths', () => {
    for (const id of ['s2', 's4', 's12'] as const) {
        test.skipIf(unavailable !== undefined)(
            `render byte-identical PDFs for ${id}`,
            async () => {
                const assets = await loadAssets()
                const scenario = scenarios[id]
                await scenario.prepare?.()
                const pdfs = await Promise.all(
                    paths.map(async (path) => {
                        const renderer = await (
                            await libraries[path].load()
                        ).setup(assets)
                        return renderer.render(scenario)
                    }),
                )
                const [factories, ...others] = pdfs
                for (const pdf of others) {
                    expect(
                        Buffer.compare(pdf, factories ?? new Uint8Array()),
                    ).toBe(0)
                }
            },
            120_000,
        )
    }
})
