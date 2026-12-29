import { arrayBufferBytes } from '../engine/array-buffer-bytes.ts'
import { RentnerPdfError } from '../engine/errors.ts'
import { fontBytes } from '../engine/fonts.ts'
import { encodeAnnotations } from './annotations.ts'
import { mergeFile } from './blobs.ts'
import {
    invoiceReader,
    prepareWriter,
    renderPageView,
    retireDocument,
} from './internal-document.ts'
import { copyFrame, createCache } from './page-cache.ts'
import { contentSize, freezeContent, freezeOutline } from './page-content.ts'
import { createScheduler } from './scheduler.ts'
import type {
    InternalRenderOptions,
    InternalViewerDocument,
    PageRenderer,
    RenderPageView,
} from './Types/document.types.ts'
import type { PdfPageBitmap } from './Types/protocol.types.ts'
import type {
    PdfOutlineItem,
    PdfPageContent,
    PdfPageFrame,
    PdfViewerDocument,
} from './Types/viewer.types.ts'

export function createDocument(
    renderer: PageRenderer,
    sizes: Float64Array,
    cacheBytes: number,
    invoiceWasm: URL,
): PdfViewerDocument {
    const frames = createCache<PdfPageFrame | PdfPageBitmap>(
        cacheBytes,
        128,
        copyFrame,
    )
    const content = createCache<PdfPageContent>(
        Math.min(cacheBytes, 8 * 1024 * 1024),
        1024,
    )
    const outline = createCache<readonly PdfOutlineItem[]>(1, 1)
    const { schedule, close } = createScheduler(renderer, frames)
    let closed = false
    let exports = 0
    let isRetired = false
    const pageCount = sizes.length / 2

    function checkOpen(): void {
        if (closed)
            throw new RentnerPdfError('ENGINE_CLOSED', 'PDF viewer is closed')
    }
    function checkPage(index: number): void {
        checkOpen()
        if (!Number.isInteger(index) || index < 0 || index >= pageCount)
            throw new RangeError('PDF page index is out of range')
    }

    async function render(
        index: number,
        options: InternalRenderOptions = {},
        readOnly = false,
    ) {
        checkPage(index)
        const { scale = 1, kind } = options
        if (!Number.isFinite(scale) || scale <= 0)
            throw new RangeError('PDF page scale must be positive and finite')
        return schedule(
            index + '@' + scale + kind,
            options,
            () => renderer.render(index, scale, kind),
            frames,
            (frame) => frame.width * frame.height * 4,
            copyFrame,
            readOnly,
        )
    }

    const doc: InternalViewerDocument = {
        pageCount,
        isEncrypted: renderer.encrypted,
        initialView: renderer.initialView,
        async getOutline(options = {}) {
            checkOpen()
            return schedule(
                'outline',
                options,
                async () => freezeOutline(await renderer.outline()),
                outline,
                () => 1,
            )
        },
        async getInvoiceFile(options = {}) {
            checkOpen()
            return schedule('invoice', options, () => renderer.invoice())
        },
        [invoiceReader]: {
            wasm: invoiceWasm,
            async read(xml, limits, options = {}) {
                checkOpen()
                return schedule('', options, () =>
                    renderer.readInvoice(xml, limits, options.validate),
                )
            },
        },
        getPageSize(index) {
            checkPage(index)
            return { width: sizes[index * 2]!, height: sizes[index * 2 + 1]! }
        },
        async getPageContent(index, options = {}) {
            checkPage(index)
            return schedule(
                'content:' + index,
                options,
                async () => freezeContent(await renderer.content(index)),
                content,
                contentSize,
                undefined,
                true,
            )
        },
        async getPdfBlob(options = {}) {
            checkOpen()
            const values = options.formValues && { ...options.formValues }
            const fonts = options.formFonts?.map(
                (font, index) =>
                    new Blob([
                        arrayBufferBytes(
                            fontBytes(font, `formFonts[${index}]`),
                        ),
                    ]),
            )
            const pages = options.pages && [...options.pages]
            const before = options.before?.map(mergeFile)
            const after = options.after?.map(mergeFile)
            const parts =
                pages || before?.length || after?.length
                    ? { pages, before, after }
                    : undefined
            const annotations = encodeAnnotations(
                options.annotations ?? [],
                checkPage,
            )
            exports++
            try {
                return await schedule('', options, () =>
                    renderer.file({ values, fonts, annotations, parts }),
                )
            } finally {
                exports--
                if (isRetired && exports === 0) doc.close()
            }
        },
        renderPage: (index, options) =>
            render(index, options) as Promise<PdfPageFrame>,
        [renderPageView]: ((index, options) =>
            render(index, options, true)) as RenderPageView,
        [retireDocument]() {
            isRetired = true
            if (exports === 0) doc.close()
        },
        [prepareWriter]() {
            if (!closed) renderer.prepareWriter()
        },
        close() {
            if (closed) return
            closed = true
            close()
            frames[2]()
            content[2]()
            outline[2]()
        },
    }
    return doc
}
