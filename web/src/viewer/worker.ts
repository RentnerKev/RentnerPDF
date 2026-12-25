// Bundled as a dedicated module worker next to the binaries of the viewer and
// the invoice reader. Only the reader of PDFs loads for the first page.
import {
    invoiceWasmEngine,
    readWithin,
} from '../invoice/wasm-invoice-reader.ts'
import { toWorkerError } from '../worker/protocol.ts'
import type { ViewerRequest } from './Types/protocol.types.ts'
import type {
    PdfInvoiceFile,
    PdfOutlineItem,
    PdfPageContent,
} from './Types/viewer.types.ts'
import type { PdfExports, ViewerExports } from './Types/worker.types.ts'
import {
    invoiceUrl,
    loadFonts,
    prepareModule,
    script,
} from './worker-assets.ts'
import { check, dropInstance, readContent } from './worker-engine.ts'
import { exportLayout, writeParts } from './worker-export.ts'
import { fill } from './worker-fill.ts'
import { takeFrame } from './worker-frame.ts'
import { open } from './worker-open.ts'
import { port, post } from './worker-port.ts'
import { supplyImageModule, supplyStandardFonts } from './worker-supplies.ts'

const utf8Decoder = new TextDecoder()

function json<T>(bytes: Uint8Array): T {
    return JSON.parse(utf8Decoder.decode(bytes)) as T
}

/** The length of the name, the name and the XML. Nothing without a file. */
function readInvoice(viewer: ViewerExports): PdfInvoiceFile | undefined {
    if (!viewer.rpdf_viewer_content_len()) return undefined
    return readContent(viewer, (bytes) => {
        const length = new DataView(bytes.buffer, bytes.byteOffset).getUint32(
            0,
            true,
        )
        return {
            name: utf8Decoder.decode(bytes.subarray(4, 4 + length)),
            xml: new Blob([bytes.subarray(4 + length)], { type: 'text/xml' }),
        }
    })
}

let viewer: ViewerExports | undefined
let partialFile = false

function needsData(reader: ViewerExports, status: number): boolean {
    const id = reader.rpdf_viewer_take_missing() >>> 0
    if (partialFile && (id || status)) {
        post({ type: 'missing', id })
        return true
    }
    check(status)
    return false
}

async function answer(request: ViewerRequest): Promise<void> {
    switch (request.type) {
        case 'prepare':
            if (request.writer === true) {
                await prepareModule('writer').catch(() => undefined)
                return
            }
            // Compilation (and font warmup for layouts) overlaps input loading.
            // Only 'open' replies to the owner, including on speculative failure.
            await Promise.all([
                prepareModule(request.layout === true ? 'layout' : 'pdf').catch(
                    () => undefined,
                ),
                request.layout === true
                    ? loadFonts().catch(() => undefined)
                    : undefined,
            ])
            return
        case 'open':
            partialFile = request.partial === true
            viewer = await open(request)
            return
        case 'content': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            if (
                needsData(
                    viewer,
                    viewer.rpdf_viewer_page_content(request.index),
                )
            )
                return
            post({
                type: 'content',
                content: readContent(viewer, json<PdfPageContent>),
            })
            return
        }
        case 'outline': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            if (needsData(viewer, viewer.rpdf_viewer_outline())) return
            post({
                type: 'outline',
                items: readContent(viewer, json<readonly PdfOutlineItem[]>),
            })
            return
        }
        case 'invoice': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            const reader = viewer as PdfExports
            if (needsData(reader, reader.rpdf_viewer_invoice())) return
            post({ type: 'invoice', file: readInvoice(reader) })
            return
        }
        case 'readInvoice': {
            // The reader has its own module, apart from the open document,
            // and validates with it too.
            const engine = await invoiceWasmEngine(invoiceUrl)
            post({
                type: 'invoiceReading',
                json: readWithin(
                    request.validate ? engine.validate : engine.read,
                    request.xml,
                    request.limits,
                ),
            })
            return
        }
        case 'fill': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            const filled = await fill(request.pdf, request, request.writer)
            post({
                type: 'exported',
                pdf: await writeParts(filled, request.parts),
            })
            return
        }
        case 'export': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            const { source, annotations, parts, writer } = request
            let pdf =
                'layout' in source
                    ? await exportLayout(source.layout)
                    : source.pdf
            if (annotations) pdf = await fill(pdf, { annotations }, writer)
            post({ type: 'exported', pdf: await writeParts(pdf, parts) })
            return
        }
        case 'writeLayout':
            // Only the PDF writer and the fonts load, apart from any document.
            post({ type: 'exported', pdf: await exportLayout(request.layout) })
            return
        case 'render': {
            if (!viewer) throw new Error('PDF viewer has no open document')
            const reader = viewer
            const { index, scale, kind } = request
            function draw() {
                return kind === 'transparent' &&
                    'rpdf_viewer_render_transparent' in reader
                    ? (reader as PdfExports).rpdf_viewer_render_transparent(
                          index,
                          scale,
                      )
                    : reader.rpdf_viewer_render(index, scale)
            }
            try {
                // Earlier pages and text requests may already name the fonts.
                await supplyStandardFonts(reader)
                let status = draw()
                if (await supplyImageModule()) status = draw()
                if (status === 0 && (await supplyStandardFonts(reader)))
                    status = draw()
                if (needsData(reader, status)) return
                const frame = takeFrame(reader, kind)
                post({ type: 'rendered', frame }, [
                    'bitmap' in frame ? frame.bitmap : frame.rgba.buffer,
                ])
            } finally {
                // Before the next request, also when the page fails after its
                // first drawing: one whose mask lacks the image module has a
                // frame already.
                reader.rpdf_viewer_release_frame()
            }
            return
        }
        default:
            return request satisfies never
    }
}

function isViewerRequest(value: unknown): value is ViewerRequest {
    if (typeof value !== 'object' || value === null) return false
    const type: unknown = Reflect.get(value, 'type')
    return (
        type === 'prepare' ||
        type === 'open' ||
        type === 'render' ||
        type === 'content' ||
        type === 'fill' ||
        type === 'outline' ||
        type === 'invoice' ||
        type === 'readInvoice' ||
        type === 'export' ||
        type === 'writeLayout'
    )
}

port.addEventListener('message', (event) => {
    // Dedicated worker messages normally have an empty origin and no
    // Window/MessagePort source. Reject any unexpected sender or origin,
    // including opaque 'null' origins.
    if (event.source !== null && event.source !== undefined) return
    if (
        event.origin !== undefined &&
        event.origin !== '' &&
        (script.origin === 'null' || event.origin !== script.origin)
    )
        return
    if (!isViewerRequest(event.data)) return
    void answer(event.data).catch((error: unknown) => {
        if (error instanceof Error && error.name === 'RuntimeError')
            dropInstance()
        post({ type: 'failed', error: toWorkerError(error) })
    })
})
