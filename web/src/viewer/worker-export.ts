import { engineError, withEngineErrorData } from '../engine/errors.ts'
import { mergeParts, pageEntries } from '../engine/page-export.ts'
import * as binding from '../wasm/abi.ts'
import { withDictionaries } from '../wasm/dictionaries.ts'
import type { WasmEngine } from '../wasm/Types/binding.types.ts'
import { readBlob } from './blobs.ts'
import { maxPdfBytes } from './limits.ts'
import type {
    ViewerFileParts,
    ViewerLayoutInput,
} from './Types/protocol.types.ts'
import type { LayoutBytes } from './Types/worker.types.ts'
import { engineUrl } from './worker-assets.ts'
import { readLayout } from './worker-layout.ts'
import { loadDictionary } from './worker-supplies.ts'

// Only a print or download of a direct layout, the PDF of invoice XML, an
// export of selected pages and merging need the PDF writer.
function loadWriter() {
    return binding.default(engineUrl)
}

/** The PDF that `produce` gets from an engine with the fonts of a layout. */
async function writePdf(
    produce: (engine: WasmEngine) => Uint8Array,
    fonts: LayoutBytes['fonts'] = [],
    fontFallback: ViewerLayoutInput['fontFallback'] = [],
): Promise<Blob> {
    const values = binding.createWasmValues(binding, {
        engineError,
        withEngineErrorData,
    })
    const options = new binding.EngineOptions()
    options.setLimit('maxInputBytes', 32 * 1024 * 1024)
    options.setLimit('maxAssetBytes', maxPdfBytes)
    for (const rule of fontFallback)
        options.addFontFallback(rule.script, [...rule.families], rule.language)
    const engine = values.instantiateEngine(options, fonts)
    try {
        const pdf = await withDictionaries(() => produce(engine), {
            takeMissing: binding.takeMissingDictionaries,
            supply: (slot) =>
                loadDictionary(slot, (file) =>
                    binding.supplyDictionary(slot, file),
                ),
        })
        return new Blob([pdf as Uint8Array<ArrayBuffer>], {
            type: 'application/pdf',
        })
    } finally {
        engine.free()
    }
}

// Reuse the immutable layout snapshot so asynchronous user components never
// run twice.
export async function exportLayout(layout: ViewerLayoutInput): Promise<Blob> {
    const [{ ir, assets, fonts }] = await Promise.all([
        readLayout(layout),
        loadWriter(),
    ])
    return writePdf(
        (engine) => engine.render(ir, [...assets]),
        fonts,
        layout.fontFallback,
    )
}

/** The selected pages of a PDF between the others, or the PDF as it is. */
export async function writeParts(
    pdf: Blob,
    { pages, before = [], after = [] }: ViewerFileParts = {},
): Promise<Blob> {
    if (before.length || after.length) {
        const merged = [...before, { pdf, pages }, ...after]
        const size = merged.reduce((sum, file) => sum + file.pdf.size, 0)
        // Before all of them are in memory. The engine has the same limit.
        if (size > maxPdfBytes)
            throw engineError(
                'LIMIT_EXCEEDED',
                'The PDFs to merge exceed the limit of 128 MiB',
            )
        const [sources] = await Promise.all([
            Promise.all(
                merged.map(async (file) => ({
                    pdf: await readBlob(file.pdf),
                    pages: file.pages,
                })),
            ),
            loadWriter(),
        ])
        const { files, parts } = mergeParts(sources)
        return writePdf((engine) => engine.mergePdfs(files, parts))
    }
    if (pages === undefined) return pdf
    const entries = pageEntries(pages)
    const [source] = await Promise.all([readBlob(pdf), loadWriter()])
    return writePdf((engine) => engine.exportPages(source, entries))
}
