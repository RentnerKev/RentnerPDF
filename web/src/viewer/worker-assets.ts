// The files that the worker loads: its WebAssembly modules and the fonts.
import { defaultFontFiles } from '../engine/default-font-urls.ts'
import { readFontFiles } from '../engine/default-fonts.ts'
import { engineError } from '../engine/errors.ts'
import { compile } from '../wasm/instance.ts'

// These paths are relative to the shipped wasm/pkg/rentnerpdf_viewer.js.
// Static URLs also let the application's bundler assign hashed filenames.
export const script = new URL(import.meta.url)
function withScriptQuery(url: URL): URL {
    if (script.search && !url.search) url.search = script.search
    return url
}
export const moduleUrls = {
    pdf: withScriptQuery(new URL('./rentnerpdf_viewer.wasm', import.meta.url)),
    layout: withScriptQuery(
        new URL('./rentnerpdf_viewer_layout.wasm', import.meta.url),
    ),
    // Decodes the JPEG 2000 and JBIG2 images of a page.
    images: withScriptQuery(
        new URL('./rentnerpdf_viewer_images.wasm', import.meta.url),
    ),
    // Decrypts protected PDFs.
    security: withScriptQuery(
        new URL('./rentnerpdf_viewer_security.wasm', import.meta.url),
    ),
    // Saves edited forms, highlights and comments.
    writer: withScriptQuery(
        new URL('./rentnerpdf_viewer_writer.wasm', import.meta.url),
    ),
} as const
type ModuleName = keyof typeof moduleUrls
// Read and validate invoice XML for a page that cannot instantiate the
// reader itself.
export const invoiceUrl = withScriptQuery(
    new URL('./rentnerpdf_invoice.wasm', import.meta.url),
)
// Writes PDFs, which only a print, a download or an export needs.
export const engineUrl = withScriptQuery(
    new URL('./rentnerpdf_browser.wasm', import.meta.url),
)
// For the line breaks of some scripts, in the order of `dictionaryFiles`.
export const dictionaryUrls = [
    new URL('./rentnerpdf_dictionary_thai.bin', import.meta.url),
    new URL('./rentnerpdf_dictionary_lao.bin', import.meta.url),
    new URL('./rentnerpdf_dictionary_khmer.bin', import.meta.url),
    new URL('./rentnerpdf_dictionary_myanmar.bin', import.meta.url),
].map(withScriptQuery)
const fontUrls = {
    'NotoSans-Regular.ttf': withScriptQuery(
        new URL('../../fonts/NotoSans-Regular.ttf', import.meta.url),
    ),
    'NotoSans-Bold.ttf': withScriptQuery(
        new URL('../../fonts/NotoSans-Bold.ttf', import.meta.url),
    ),
    'NotoSans-Italic.ttf': withScriptQuery(
        new URL('../../fonts/NotoSans-Italic.ttf', import.meta.url),
    ),
    'NotoSans-BoldItalic.ttf': withScriptQuery(
        new URL('../../fonts/NotoSans-BoldItalic.ttf', import.meta.url),
    ),
} as const
// Substitutes for the 14 standard fonts, in the slot order of
// STANDARD_FONT_FILES in core/src/viewer/standard_fonts.rs.
export const standardFontUrls = [
    new URL('../../fonts/FoxitSans.pfb', import.meta.url),
    new URL('../../fonts/FoxitSansBold.pfb', import.meta.url),
    new URL('../../fonts/FoxitSansItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitSansBoldItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitFixed.pfb', import.meta.url),
    new URL('../../fonts/FoxitFixedBold.pfb', import.meta.url),
    new URL('../../fonts/FoxitFixedItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitFixedBoldItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitSerif.pfb', import.meta.url),
    new URL('../../fonts/FoxitSerifBold.pfb', import.meta.url),
    new URL('../../fonts/FoxitSerifItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitSerifBoldItalic.pfb', import.meta.url),
    new URL('../../fonts/FoxitSymbol.pfb', import.meta.url),
    new URL('../../fonts/FoxitDingbats.pfb', import.meta.url),
].map(withScriptQuery)

const modules = new Map<ModuleName, Promise<object>>()
let defaultFontsPromise: Promise<Uint8Array[]> | undefined
let formFontPromise: Promise<Uint8Array[]> | undefined

export function prepareModule(name: ModuleName): Promise<object> {
    let module = modules.get(name)
    if (!module) {
        module = compile(moduleUrls[name]).catch((error: unknown) => {
            modules.delete(name)
            throw error
        })
        modules.set(name, module)
    }
    return module
}

export function loadFonts(): Promise<Uint8Array[]> {
    defaultFontsPromise ??= readFontFiles(
        defaultFontFiles.map((name) => fontUrls[name]),
    ).catch((error: unknown) => {
        defaultFontsPromise = undefined
        throw error
    })
    return defaultFontsPromise
}

export async function loadFormFont(): Promise<Uint8Array> {
    formFontPromise ??= (
        defaultFontsPromise ?? readFontFiles([fontUrls['NotoSans-Regular.ttf']])
    ).catch((error: unknown) => {
        formFontPromise = undefined
        throw error
    })
    const [font] = await formFontPromise
    if (!font)
        throw engineError(
            'INCOMPLETE_RENDER',
            'The packaged Noto Sans font is required to export this PDF form',
        )
    return font
}
