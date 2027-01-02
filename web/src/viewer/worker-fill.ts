import { utf8Encoder } from '../engine/bytes.ts'
import { engineError } from '../engine/errors.ts'
import { readBlob } from './blobs.ts'
import type { ViewerFileRequest } from './Types/protocol.types.ts'
import type { PdfFormValues } from './Types/viewer.types.ts'
import type { LayoutExports, WriterExports } from './Types/worker.types.ts'
import { loadFormFont, prepareModule } from './worker-assets.ts'
import {
    check,
    copyBytes,
    formFontRequired,
    formGlyphMissing,
    formShapingRequired,
    instantiate,
    readContent,
    viewerModule,
    write,
} from './worker-engine.ts'
import { runLayout } from './worker-supplies.ts'

const maxFormInputBytes = 1024 * 1024
const maxFormFieldBytes = 65536

// Two little-endian lengths per pair. Reserve no more than the native
// input budget, sized tightly to the actual entries.
function encodeEdits(values: PdfFormValues): Uint8Array {
    const entries = Object.entries(values)
    let estimated = 0
    for (const [key, value] of entries) {
        if (typeof value !== 'string')
            throw new TypeError('Expected a PDF form string')
        estimated += 8 + (key.length + value.length) * 3
    }
    const bytes = new Uint8Array(Math.min(maxFormInputBytes, estimated))
    const lengths = new DataView(bytes.buffer)
    let offset = 0
    for (const entry of entries) {
        for (const value of entry) {
            if (offset + 4 > bytes.length)
                throw engineError(
                    'LIMIT_EXCEEDED',
                    'PDF form edit limit exceeded',
                )
            const { read, written } = utf8Encoder().encodeInto(
                value,
                bytes.subarray(offset + 4),
            )
            if (read !== value.length || written > maxFormFieldBytes)
                throw engineError(
                    'LIMIT_EXCEEDED',
                    'PDF form edit limit exceeded',
                )
            lengths.setUint32(offset, written, true)
            offset += 4 + written
        }
    }
    return bytes.subarray(0, offset)
}

/**
 * The complete PDF with changed form values, highlights and comments. The
 * module that writes them opens the file in an instance of its own, apart
 * from the document on screen.
 */
export async function fill(
    pdf: Blob,
    { values = {}, fonts = [], annotations }: ViewerFileRequest,
    cachedWriter?: object,
): Promise<Blob> {
    const edits = encodeEdits(values)
    const [compiled, bytes] = await Promise.all([
        viewerModule('writer', cachedWriter),
        readBlob(pdf),
    ])
    const writer = instantiate<WriterExports>(compiled)
    write(writer, bytes)
    check(writer.rpdf_viewer_open())
    function run() {
        write(writer, edits)
        return writer.rpdf_viewer_fill()
    }
    function addFont(font: Uint8Array, isSupplied: boolean) {
        write(writer, font)
        check(writer.rpdf_viewer_form_font(Number(isSupplied)))
    }
    if (annotations) {
        write(writer, await readBlob(annotations))
        check(writer.rpdf_viewer_annotations())
    }
    let status = run()
    if (status === formFontRequired) {
        addFont(await loadFormFont(), false)
        status = run()
    }
    if (
        fonts.length > 0 &&
        (status === formGlyphMissing || status === formShapingRequired)
    ) {
        for (const font of await readFonts(fonts)) addFont(font, true)
        status = run()
    }
    if (status === formShapingRequired) {
        write(writer, await shape(readContent(writer, copyBytes)))
        check(writer.rpdf_viewer_form_text())
        status = run()
    }
    check(status)
    return readContent(
        writer,
        (data) => new Blob([data], { type: 'application/pdf' }),
    )
}

/** Whether the bytes are a WOFF2 or WOFF file: "wOF2" or "wOFF". */
function isWebFont(font: Uint8Array): boolean {
    return font[0] === 0x77 && font[1] === 0x4f && font[2] === 0x46
}

// Only the layout module can unpack web fonts.
async function readFonts(fonts: readonly Blob[]): Promise<Uint8Array[]> {
    const files = await Promise.all(fonts.map(readBlob))
    if (!files.some(isWebFont)) return files
    const layout = instantiate<LayoutExports>(await prepareModule('layout'))
    return files.map((font) => {
        if (!isWebFont(font)) return font
        write(layout, font)
        check(layout.rpdf_viewer_unpack_font())
        return readContent(layout, copyBytes)
    })
}

// Only the layout module has the text engine.
async function shape(requests: Uint8Array): Promise<Uint8Array> {
    const layout = instantiate<LayoutExports>(await prepareModule('layout'))
    await runLayout(layout, () => {
        write(layout, requests)
        check(layout.rpdf_viewer_shape())
    })
    return readContent(layout, copyBytes)
}
