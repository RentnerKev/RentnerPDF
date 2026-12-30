// The `{ document }` sources of the viewer: evaluates the elements and encodes
// them for the layout engine. It is loaded for the first one, because a viewer
// of PDFs does not need it.
import { throwIfAborted } from '../engine/abort.ts'
import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { encodeDocument } from '../engine/encode.ts'
import { toRentnerPdfError } from '../engine/errors.ts'
import { fontFiles, readFonts } from '../engine/font-files.ts'
import { prepareInput } from '../engine/prepare.ts'
import { isFileSource } from '../ir/file-source.ts'
import type { DocumentInput } from '../ir/Types/input.types.ts'
import type { ViewerLayoutInput } from './Types/protocol.types.ts'
import type { PdfDocumentSource, PdfInvoiceFile } from './Types/viewer.types.ts'

/** The invoice that the PDF of a layout would contain. */
function invoiceOf({
    facturX,
    attachments,
}: DocumentInput): PdfInvoiceFile | undefined {
    const name = facturX?.documentFileName ?? 'factur-x.xml'
    const src = facturX && attachments?.find((file) => file.name === name)?.src
    // A browser has no files, so `encodeDocument()` has refused one before.
    return src === undefined || isFileSource(src)
        ? undefined
        : {
              name,
              xml: new Blob(
                  [src instanceof Uint8Array ? arrayBufferBytes(src) : src],
                  { type: 'text/xml' },
              ),
          }
}

/** The input of `source` for the worker, as it is at the time of the call. */
export async function layoutInput(
    source: PdfDocumentSource,
    signal: AbortSignal | undefined,
): Promise<ViewerLayoutInput> {
    const [fonts, { document, locate }] = await Promise.all([
        readFonts(fontFiles(source.fonts), signal),
        prepareInput(source.document, signal),
    ])
    throwIfAborted(signal)
    try {
        // Snapshot immutable Blobs once so open, worker restart, and PDF export
        // pass zero-copy Blob handles without cloning asset bytes per message.
        const encoded = encodeDocument(document)
        return {
            ir: new Blob([arrayBufferBytes(encoded.ir)]),
            assets: encoded.assets.map(
                (asset) => new Blob([arrayBufferBytes(asset)]),
            ),
            fonts: fonts.map((font) => new Blob([arrayBufferBytes(font)])),
            hasDefaultFonts: source.defaultFont !== false,
            fontFallback: structuredClone(source.fontFallback ?? []),
            invoice: invoiceOf(document),
        }
    } catch (error) {
        throw toRentnerPdfError(error, locate)
    }
}
