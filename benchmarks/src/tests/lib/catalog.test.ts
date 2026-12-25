import { describe, expect, test } from 'bun:test'
import { mkdtemp, rm, writeFile } from 'node:fs/promises'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
    ICON_COUNT,
    loadCatalogImages,
    PHOTO_COUNT,
    sampleImages,
} from '../../lib/catalog.ts'

function files(kind: 'photo' | 'icon', count: number): string[] {
    return Array.from(
        { length: count },
        (_, index) =>
            `${kind}-${String(index + 1).padStart(2, '0')}.${kind === 'photo' ? 'jpg' : 'png'}`,
    )
}

async function withDirectory(
    use: (directory: string) => Promise<void>,
): Promise<void> {
    const directory = await mkdtemp(join(tmpdir(), 'rentnerpdf-catalog-'))
    try {
        await use(directory)
    } finally {
        await rm(directory, { recursive: true, force: true })
    }
}

describe('S5 image cache', () => {
    test('rewrites the images a killed run left empty', () =>
        withDirectory(async (directory) => {
            // Every name exists, but the run ended before the bytes arrived.
            await Promise.all(
                [
                    ...files('photo', PHOTO_COUNT),
                    ...files('icon', ICON_COUNT),
                ].map((file) => writeFile(join(directory, file), '')),
            )
            const { photos, icons } = await loadCatalogImages(directory)
            const sample = sampleImages()
            expect(photos).toHaveLength(PHOTO_COUNT)
            expect(icons).toHaveLength(ICON_COUNT)
            expect(photos[0]).toEqual(sample.photos[0])
            expect(icons[0]).toEqual(sample.icons[0])
            expect(
                [...photos, ...icons].every((bytes) => bytes.length > 0),
            ).toBe(true)
        }))

    test('reuses a complete set of images', () =>
        withDirectory(async (directory) => {
            await loadCatalogImages(directory)
            const cached = new Uint8Array([1, 2, 3])
            const [first = ''] = files('photo', 1)
            await writeFile(join(directory, first), cached)
            const { photos } = await loadCatalogImages(directory)
            expect(photos[0]).toEqual(cached)
        }))
})
