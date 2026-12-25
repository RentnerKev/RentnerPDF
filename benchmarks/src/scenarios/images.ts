import {
    type CatalogImages,
    ICON_COUNT,
    loadCatalogImages,
    PHOTO_COUNT,
} from '../lib/catalog.ts'
import type { CatalogCell, ImagesScenario } from './Types/scenario.types.ts'

// S5: an image catalog of 50 JPEG photos and 20 PNGs with alpha, each drawn
// at 150 × 112.5 pt with a caption, three per row and twelve per A4 page:
// six pages. Every library places the same cells on the same pages.

const PER_PAGE = 12
const PER_ROW = 3

const cells: CatalogCell[] = [
    ...Array.from({ length: PHOTO_COUNT }, (_, index) => ({
        kind: 'photo' as const,
        index,
        caption: `Photo ${String(index + 1).padStart(2, '0')}`,
    })),
    ...Array.from({ length: ICON_COUNT }, (_, index) => ({
        kind: 'icon' as const,
        index,
        caption: `Icon ${String(index + 1).padStart(2, '0')}`,
    })),
]

function chunk<T>(items: readonly T[], size: number): T[][] {
    return Array.from({ length: Math.ceil(items.length / size) }, (_, index) =>
        items.slice(index * size, index * size + size),
    )
}

let loaded: CatalogImages | undefined

export const imagesScenario: ImagesScenario = {
    id: 's5',
    kind: 'images',
    title: 'Image-heavy: 50 JPEGs + 20 PNGs with alpha',
    pages: Math.ceil(cells.length / PER_PAGE),
    pageRows: chunk(cells, PER_PAGE).map((page) => chunk(page, PER_ROW)),
    cell: { widthPt: 150, heightPt: 112.5, columnGapPt: 15, rowGapPt: 12 },
    minImages: cells.length,
    expectedText: ['Photo 01', 'Photo 50', 'Icon 01', 'Icon 20'],
    allText: cells.map((cell) => cell.caption),
    prepare: async () => {
        loaded ??= await loadCatalogImages()
    },
    images: () => {
        if (loaded === undefined) {
            throw new Error('S5 images are not loaded; call prepare() first')
        }
        return loaded
    },
}
