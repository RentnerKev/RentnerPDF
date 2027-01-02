// What a page asks for only once it draws: substitutes for fonts that a PDF
// does not embed, and the module for some image formats. And what a layout
// needs for its line breaks: the dictionaries of some scripts.
import { readFontFile, readFontFiles } from '../engine/default-fonts.ts'
import { engineError, errorMessage } from '../engine/errors.ts'
import { dictionaryTimeoutMs, withDictionaries } from '../wasm/dictionaries.ts'
import { lacksImageModule, useImageModule } from './image-module.ts'
import type {
    LayoutExports,
    PdfExports,
    ViewerExports,
} from './Types/worker.types.ts'
import {
    dictionaryUrls,
    moduleUrls,
    prepareModule,
    standardFontUrls,
} from './worker-assets.ts'
import { write } from './worker-engine.ts'

const standardFonts = new Map<number, Promise<Uint8Array>>()
// The substitutes that failed to load or that the engine refused. Their
// URLs stay the same for the worker, so no document and no reopening after
// a missing range asks for them again.
let failedStandardFonts = 0

function loadStandardFont(slot: number, url: URL): Promise<Uint8Array> {
    let loading = standardFonts.get(slot)
    if (!loading) {
        loading = readFontFiles([url]).then(([font]) => {
            if (!font) throw new Error(`Cannot read ${url.href}`)
            return font
        })
        standardFonts.set(slot, loading)
    }
    return loading
}

/**
 * Hands the engine the substitutes for the standard fonts that the open PDF
 * uses without embedding them. Whether it got any new ones. Text in a font
 * whose substitute cannot be loaded stays hidden, as before.
 */
export async function supplyStandardFonts(
    viewer: ViewerExports,
): Promise<boolean> {
    if (!('rpdf_viewer_missing_fonts' in viewer)) return false
    const reader = viewer as PdfExports
    const missing = reader.rpdf_viewer_missing_fonts() & ~failedStandardFonts
    if (!missing) return false
    const slots = standardFontUrls.flatMap((url, slot) =>
        missing & (1 << slot) ? [{ slot, url }] : [],
    )
    const fonts = await Promise.allSettled(
        slots.map(({ slot, url }) => loadStandardFont(slot, url)),
    )
    let isSupplied = false
    for (const [index, font] of fonts.entries()) {
        const { slot, url } = slots[index]!
        if (font.status === 'fulfilled') {
            write(reader, font.value)
            if (reader.rpdf_viewer_standard_font(slot) === 0) {
                isSupplied = true
                continue
            }
        }
        failedStandardFonts |= 1 << slot
        console.warn(
            `RentnerPDF viewer: cannot use the standard font substitute ${url.href}, so its text stays hidden`,
            font.status === 'rejected' ? font.reason : undefined,
        )
    }
    return isSupplied
}

/**
 * Loads the module that decodes the images which the page asked for in vain.
 * Whether the page has to be drawn again. Unlike text without a substitute
 * font, a page never appears without its images: it may be a scan.
 */
export async function supplyImageModule(): Promise<boolean> {
    if (!lacksImageModule()) return false
    const compiled = await prepareModule('images').catch((cause: unknown) => {
        throw engineError(
            'INCOMPLETE_RENDER',
            `Cannot load ${moduleUrls.images.href}, which decodes the JPEG 2000 and JBIG2 images of this page: ${String(cause)}`,
        )
    })
    useImageModule(compiled)
    return true
}

/**
 * Hands `supply` the dictionary for a slot. Without it, the text would break
 * at other places than in the PDF.
 */
export async function loadDictionary(
    slot: number,
    supply: (file: Uint8Array) => void,
): Promise<void> {
    const url = dictionaryUrls[slot]!
    try {
        supply(
            await readFontFile(url, AbortSignal.timeout(dictionaryTimeoutMs)),
        )
    } catch (cause) {
        throw engineError(
            'INCOMPLETE_RENDER',
            `Cannot use ${url.href}, the dictionary for the line breaks of this text: ${errorMessage(cause)}`,
        )
    }
}

/**
 * Runs the layout module, and again with each dictionary that its text
 * needs. `run` writes the input, which the module consumes.
 */
export function runLayout(
    layout: LayoutExports,
    run: () => void,
): Promise<void> {
    return withDictionaries(run, {
        takeMissing: () => layout.rpdf_viewer_take_missing_dictionaries(),
        supply: (slot) =>
            loadDictionary(slot, (file) => {
                write(layout, file)
                if (layout.rpdf_viewer_add_dictionary(slot) !== 0)
                    throw new Error('the file holds no dictionary')
            }),
    })
}
