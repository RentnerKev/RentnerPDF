import { readBlob } from './blobs.ts'
import type { ViewerLayoutInput } from './Types/protocol.types.ts'
import { loadFonts } from './worker-assets.ts'

export interface LayoutBytes {
    readonly ir: Uint8Array
    readonly assets: readonly Uint8Array[]
    /** Font files in registration order and whether they are defaults. */
    readonly fonts: readonly (readonly [Uint8Array, boolean])[]
}

export async function readLayout(
    layout: ViewerLayoutInput,
): Promise<LayoutBytes> {
    const [ir, assets, fonts, defaultFonts] = await Promise.all([
        readBlob(layout.ir),
        Promise.all(layout.assets.map(readBlob)),
        Promise.all(layout.fonts.map(readBlob)),
        layout.hasDefaultFonts ? loadFonts() : [],
    ])
    return {
        ir,
        assets,
        fonts: [
            ...fonts.map((font) => [font, false] as const),
            ...defaultFonts.map((font) => [font, true] as const),
        ],
    }
}
