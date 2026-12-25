// Bundled as a dedicated module worker next to the binaries of the viewer and
// the invoice reader. Only the reader of PDFs loads for the first page.
import { defaultFontFiles, readFontFiles } from '../engine/default-fonts.ts'
import { engineError, withEngineErrorData } from '../engine/errors.ts'
import { mergeParts, pageEntries } from '../engine/page-export.ts'
import {
    invoiceWasmEngine,
    readWithin,
} from '../invoice/wasm-invoice-reader.ts'
import * as binding from '../wasm/abi.ts'
import { compile } from '../wasm/instance.ts'
import type { WasmEngine } from '../wasm/values.ts'
import { toWorkerError } from '../worker/protocol.ts'
import {
    decodeImage,
    lacksImageModule,
    useImageModule,
    type ImageReader,
} from './image-module.ts'
import { maxPdfBytes } from './limits.ts'
import { decrypt } from './security-module.ts'
import type {
    PdfPageBitmap,
    PdfPageKind,
    ViewerFileParts,
    ViewerFileRequest,
    ViewerLayoutInput,
    ViewerRequest,
    ViewerResponse,
} from './Types/protocol.types.ts'
import type {
    PdfInvoiceFile,
    PdfPageContent,
    PdfPageFrame,
    PdfOutlineItem,
    PdfFormValues,
} from './Types/viewer.types.ts'

interface ModuleExports {
    readonly memory: { readonly buffer: ArrayBuffer }
    rpdf_viewer_abi_version(): number
    rpdf_viewer_input(length: number): number
    rpdf_viewer_content_ptr(): number
    rpdf_viewer_content_len(): number
    rpdf_viewer_release_content(): void
}

interface ViewerExports extends ModuleExports {
    rpdf_viewer_take_missing(): number
    rpdf_viewer_outline(): number
    rpdf_viewer_page_count(): number
    rpdf_viewer_page_width(index: number): number
    rpdf_viewer_page_height(index: number): number
    rpdf_viewer_page_content(index: number): number
    rpdf_viewer_render(index: number, scale: number): number
    rpdf_viewer_frame_width(): number
    rpdf_viewer_frame_height(): number
    rpdf_viewer_frame_ptr(): number
    rpdf_viewer_release_frame(): void
    rpdf_viewer_close(): void
}

interface PdfExports extends ViewerExports, ImageReader {
    rpdf_viewer_open(): number
    rpdf_viewer_open_decrypted(): number
    rpdf_viewer_is_encrypted(): number
    rpdf_viewer_invoice(): number
    rpdf_viewer_render_transparent(index: number, scale: number): number
    rpdf_viewer_missing_fonts(): number
    rpdf_viewer_standard_font(slot: number): number
}

interface LayoutExports extends ViewerExports {
    rpdf_viewer_add_font(isDefault: number): number
    rpdf_viewer_add_font_fallback(): number
    rpdf_viewer_add_asset(): number
    rpdf_viewer_open_layout(): number
    rpdf_viewer_shape(): number
}

/** Saves changes to a PDF. */
interface WriterExports extends ModuleExports {
    rpdf_viewer_open(): number
    rpdf_viewer_form_font(isSupplied: number): number
    rpdf_viewer_form_text(): number
    rpdf_viewer_annotations(): number
    rpdf_viewer_fill(): number
}

interface ViewerWorkerMessageEvent {
    readonly data: unknown
    readonly origin?: string
    readonly source?: unknown
}

interface ViewerWorkerPort {
    addEventListener(
        type: 'message',
        handle: (event: ViewerWorkerMessageEvent) => void,
    ): void
    postMessage(reply: ViewerResponse, transfer: object[]): void
}

interface PageCanvas {
    width: number
    height: number
    getContext(
        type: '2d',
        options: {
            readonly alpha: boolean
            readonly willReadFrequently: boolean
        },
    ): { putImageData(image: object, x: number, y: number): void } | null
    transferToImageBitmap(): PdfPageBitmap['bitmap']
}

declare const WebAssembly: {
    Instance: new (
        module: object,
        imports: { images: { decode: (...image: number[]) => number } },
    ) => { exports: PdfExports | LayoutExports | WriterExports }
    Module: new (bytes: ArrayBuffer) => object
}

// Only the dedicated worker's owner may supply documents. Never listen to
// window, SharedWorker, or ServiceWorker scopes if accidentally imported there.
function resolveDedicatedPort(scope: unknown): ViewerWorkerPort {
    if (
        'window' in globalThis ||
        'document' in globalThis ||
        'clients' in globalThis ||
        'onconnect' in globalThis
    )
        throw new Error(
            'The PDF viewer worker requires a dedicated worker scope',
        )
    if (
        typeof scope !== 'object' ||
        scope === null ||
        typeof Reflect.get(scope, 'addEventListener') !== 'function' ||
        typeof Reflect.get(scope, 'postMessage') !== 'function'
    )
        throw new Error(
            'The PDF viewer worker requires a dedicated worker scope',
        )
    return scope as ViewerWorkerPort
}

const port = resolveDedicatedPort(globalThis)
const browser = globalThis as unknown as {
    readonly ImageData: new (
        pixels: Uint8ClampedArray<ArrayBuffer>,
        width: number,
        height: number,
    ) => object
    readonly OffscreenCanvas?: new (width: number, height: number) => PageCanvas
    readonly navigator?: { readonly userAgentData?: object }
}
const utf8Encoder = new TextEncoder()
const utf8Decoder = new TextDecoder()

// These paths are relative to the shipped wasm/pkg/rentnerpdf_viewer.js.
// Static URLs also let the application's bundler assign hashed filenames.
const script = new URL(import.meta.url)
function withScriptQuery(url: URL): URL {
    if (script.search && !url.search) url.search = script.search
    return url
}
const moduleUrls = {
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
const invoiceUrl = withScriptQuery(
    new URL('./rentnerpdf_invoice.wasm', import.meta.url),
)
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
const standardFontUrls = [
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
const standardFonts = new Map<number, Promise<Uint8Array>>()
// The substitutes that failed to load or that the engine refused. Their
// URLs stay the same for the worker, so no document and no reopening after
// a missing range asks for them again.
let failedStandardFonts = 0
const passwordRequired = 2
const formFontRequired = 11
const formGlyphMissing = 12
const formShapingRequired = 15

function prepareModule(name: ModuleName): Promise<object> {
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

function loadFonts(): Promise<Uint8Array[]> {
    defaultFontsPromise ??= readFontFiles(
        defaultFontFiles.map((name) => fontUrls[name]),
    ).catch((error: unknown) => {
        defaultFontsPromise = undefined
        throw error
    })
    return defaultFontsPromise
}

interface LayoutBytes {
    readonly ir: Uint8Array
    readonly assets: readonly Uint8Array[]
    /** Font files in registration order and whether they are defaults. */
    readonly fonts: readonly (readonly [Uint8Array, boolean])[]
}

async function readBlob(blob: Blob): Promise<Uint8Array> {
    return new Uint8Array(await blob.arrayBuffer())
}

async function readLayout(layout: ViewerLayoutInput): Promise<LayoutBytes> {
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

function post(reply: ViewerResponse, transfer: object[] = []): void {
    try {
        port.postMessage(reply, transfer)
    } catch (error) {
        console.error('RentnerPDF viewer worker:', error)
    }
}

function check(status: number): void {
    switch (status) {
        case 0:
            return
        case 1:
            throw engineError('INVALID_DOCUMENT', 'Invalid PDF')
        case passwordRequired:
            throw engineError('INVALID_DOCUMENT', 'PDF password required')
        case 3:
            throw new RangeError('PDF page index is out of range')
        case 4:
            throw new RangeError('PDF page scale must be positive and finite')
        case 5:
            throw engineError(
                'LIMIT_EXCEEDED',
                'PDF viewer work or memory limit exceeded',
            )
        case 6:
            throw engineError('ABORTED', 'Page rendering cancelled')
        case 7:
            throw engineError(
                'INCOMPLETE_RENDER',
                'Unsupported PDF paint or compositing operation',
            )
        case 10:
            throw engineError(
                'INVALID_DOCUMENT',
                'Cannot lay out the document for preview',
            )
        case formFontRequired:
            throw engineError(
                'INCOMPLETE_RENDER',
                'The packaged Noto Sans font is required to export this PDF form',
            )
        case formGlyphMissing:
            throw engineError(
                'INCOMPLETE_RENDER',
                'A PDF form character is unavailable in the document fonts and Noto Sans. Pass a font that contains it as formFonts, or use a PDF with the required font embedded.',
            )
        case 13:
            throw engineError(
                'FONT_NOT_FOUND',
                'No font is available for the text: pass fonts with the document, or keep the default font',
            )
        case 14:
            throw engineError(
                'UNSUPPORTED_FONT',
                'A supplied font cannot be used',
            )
        default:
            throw engineError(
                'INTERNAL',
                `Unexpected PDF viewer status ${status}`,
            )
    }
}

function write(viewer: ModuleExports, bytes: Uint8Array): void {
    const ptr = viewer.rpdf_viewer_input(bytes.byteLength) >>> 0
    if (!ptr)
        throw engineError('LIMIT_EXCEEDED', 'Cannot allocate PDF viewer input')
    new Uint8Array(viewer.memory.buffer, ptr, bytes.byteLength).set(bytes)
}

function viewerModule(
    name: 'pdf' | 'layout' | 'security' | 'writer',
    cachedModule?: object,
): Promise<object> {
    // The owner can return the module this worker compiled. Never interpret
    // message data as a module URL, a response, or raw WebAssembly bytes.
    if (cachedModule !== undefined) {
        if (!(cachedModule instanceof WebAssembly.Module))
            throw new TypeError('Invalid cached PDF viewer module')
        return Promise.resolve(cachedModule)
    }
    return prepareModule(name)
}

let instance: { module: object; exports: ViewerExports } | undefined

function acquireInstance(compiled: object): ViewerExports {
    if (instance?.module === compiled) {
        instance.exports.rpdf_viewer_close()
        return instance.exports
    }
    const exports = instantiate<ViewerExports>(compiled)
    instance = { module: compiled, exports }
    return exports
}

function instantiate<Exports extends ModuleExports>(compiled: object): Exports {
    const { exports } = new WebAssembly.Instance(compiled, {
        images: {
            decode: (...image) => decodeImage(exports as PdfExports, image),
        },
    })
    if (exports.rpdf_viewer_abi_version?.() !== 7)
        throw new Error('Incompatible RentnerPDF viewer WebAssembly interface')
    return exports as ModuleExports as Exports
}

async function open({
    source,
    cachedModule,
    returnModule,
    password,
    isEncrypted,
    security,
    partial,
}: Extract<ViewerRequest, { type: 'open' }>): Promise<
    ViewerExports | undefined
> {
    // The page keeps the module this worker compiles, unless it sent one or
    // may not compile WebAssembly.
    const isReturned = returnModule === true && cachedModule === undefined
    if ('layout' in source) {
        const [compiled, { ir, assets, fonts }] = await Promise.all([
            viewerModule('layout', cachedModule),
            readLayout(source.layout),
        ])
        const viewer = acquireInstance(compiled)
        if (!('rpdf_viewer_open_layout' in viewer))
            throw new Error('Expected the layout viewer module')
        const layoutViewer = viewer as LayoutExports
        for (const [font, isDefault] of fonts) {
            write(layoutViewer, font)
            check(layoutViewer.rpdf_viewer_add_font(Number(isDefault)))
        }
        for (const rule of source.layout.fontFallback) {
            const names = [rule.script, rule.language ?? '', ...rule.families]
            write(
                layoutViewer,
                utf8Encoder.encode(names.map((name) => `${name}\0`).join('')),
            )
            check(layoutViewer.rpdf_viewer_add_font_fallback())
        }
        for (const asset of assets) {
            write(layoutViewer, asset)
            check(layoutViewer.rpdf_viewer_add_asset())
        }
        write(layoutViewer, ir)
        check(layoutViewer.rpdf_viewer_open_layout())
        return emitOpened(layoutViewer, compiled, isReturned)
    }

    if (password !== undefined && password.length > 4096)
        throw new RangeError('PDF password is too long')
    if ((password !== undefined || isEncrypted) && !security)
        void prepareModule('security').catch(() => undefined)
    let [compiled, pdf] = (await Promise.all([
        viewerModule('pdf', cachedModule),
        readBlob(source.pdf),
    ])) as [object, Uint8Array | undefined]
    const viewer = acquireInstance(compiled)
    if (!('rpdf_viewer_open' in viewer))
        throw new Error('Expected the PDF viewer module')
    const pdfViewer = viewer as PdfExports
    let status = passwordRequired
    // The engine cannot open a file that is known to be encrypted.
    if (partial || !isEncrypted) {
        write(pdfViewer, pdf!)
        // Few files are encrypted: free the copy, and read those again.
        pdf = undefined
        status = pdfViewer.rpdf_viewer_open()
        const missing = pdfViewer.rpdf_viewer_take_missing() >>> 0
        if (partial && (missing || status)) {
            post({
                type: 'missing',
                id: missing,
                cachedModule: isReturned ? compiled : undefined,
            })
            return undefined
        }
    }
    let decryption: object | undefined
    if (status === passwordRequired) {
        decryption = await viewerModule('security', security)
        pdf ??= await readBlob(source.pdf)
        // Without a password, try the empty one: it opens the files that only
        // have an owner password.
        const decrypted = decrypt(decryption, pdf, utf8Encoder.encode(password))
        pdf = undefined
        if (typeof decrypted === 'number') status = decrypted
        else {
            write(pdfViewer, decrypted)
            status = pdfViewer.rpdf_viewer_open_decrypted()
        }
    }
    if (status === passwordRequired) {
        post({
            type: 'locked',
            cachedModule: isReturned ? compiled : undefined,
        })
        return undefined
    }
    check(status)
    return emitOpened(
        pdfViewer,
        compiled,
        isReturned,
        returnModule === true && !security ? decryption : undefined,
    )
}

function emitOpened(
    viewer: ViewerExports,
    compiled: object,
    isReturned: boolean,
    security?: object,
): ViewerExports {
    const sizes = new Float64Array(viewer.rpdf_viewer_page_count() * 2)
    for (let i = 0; i < sizes.length; i += 2) {
        sizes[i] = viewer.rpdf_viewer_page_width(i / 2)
        sizes[i + 1] = viewer.rpdf_viewer_page_height(i / 2)
    }
    post(
        {
            type: 'opened',
            encrypted:
                'rpdf_viewer_is_encrypted' in viewer &&
                Boolean((viewer as PdfExports).rpdf_viewer_is_encrypted()),
            sizes,
            cachedModule: isReturned ? compiled : undefined,
            security,
        },
        [sizes.buffer],
    )
    return viewer
}

// Chromium hands a page over faster as a bitmap than as pixels. Firefox has
// the same functions, but takes longer for the bitmap than it saves. Only
// Chromium has `userAgentData`, and only with HTTPS or on localhost. Without
// it, pages go out as pixels.
const hasFastBitmaps =
    browser.OffscreenCanvas !== undefined &&
    browser.navigator?.userAgentData !== undefined
let pageCanvas: PageCanvas | undefined

/**
 * The page as a bitmap. A canvas is only fast from its second page on, so the
 * first page of each size gets nothing here and goes out as pixels. So does
 * one for which the browser has no memory left.
 */
function drawBitmap(
    pixels: Uint8ClampedArray<ArrayBuffer>,
    width: number,
    height: number,
): PdfPageBitmap | undefined {
    if (!hasFastBitmaps) return undefined
    try {
        pageCanvas ??= new browser.OffscreenCanvas(0, 0)
        if (pageCanvas.width !== width || pageCanvas.height !== height) {
            pageCanvas.width = width
            pageCanvas.height = height
            return undefined
        }
        // Not on the graphics card, whose loss would leave the page empty.
        const context = pageCanvas.getContext('2d', {
            alpha: false,
            willReadFrequently: true,
        })
        if (!context) return undefined
        context.putImageData(new browser.ImageData(pixels, width, height), 0, 0)
        return { width, height, bitmap: pageCanvas.transferToImageBitmap() }
    } catch {
        return undefined
    }
}

function takeFrame(
    viewer: ViewerExports,
    kind: PdfPageKind | undefined,
): PdfPageFrame | PdfPageBitmap {
    const width = viewer.rpdf_viewer_frame_width()
    const height = viewer.rpdf_viewer_frame_height()
    const ptr = viewer.rpdf_viewer_frame_ptr() >>> 0
    if (!ptr || !width || !height) throw new Error('Missing PDF viewer frame')
    // The WASM memory is not transferable.
    const pixels = new Uint8ClampedArray(
        viewer.memory.buffer,
        ptr,
        width * height * 4,
    )
    return (
        (kind === 'bitmap' && drawBitmap(pixels, width, height)) || {
            width,
            height,
            rgba: pixels.slice(),
        }
    )
}

function readContent<T>(
    viewer: ModuleExports,
    read: (bytes: Uint8Array<ArrayBuffer>) => T,
): T {
    try {
        const ptr = viewer.rpdf_viewer_content_ptr() >>> 0
        const length = viewer.rpdf_viewer_content_len() >>> 0
        if (!ptr || !length) throw new Error('Missing PDF viewer content')
        const bytes = new Uint8Array(viewer.memory.buffer, ptr, length)
        return read(bytes)
    } finally {
        viewer.rpdf_viewer_release_content()
    }
}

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
            const { read, written } = utf8Encoder.encodeInto(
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

async function loadFormFont(): Promise<Uint8Array> {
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

/**
 * The complete PDF with changed form values, highlights and comments. The
 * module that writes them opens the file in an instance of its own, apart
 * from the document on screen.
 */
async function fill(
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
        for (const font of await Promise.all(fonts.map(readBlob)))
            addFont(font, true)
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

function copyBytes(bytes: Uint8Array): Uint8Array {
    return bytes.slice()
}

// Only the layout module has the text engine.
async function shape(requests: Uint8Array): Promise<Uint8Array> {
    const layout = instantiate<LayoutExports>(await prepareModule('layout'))
    write(layout, requests)
    check(layout.rpdf_viewer_shape())
    return readContent(layout, copyBytes)
}

// Only a print or download of a direct layout, the PDF of invoice XML, an
// export of selected pages and merging need the PDF writer.
function loadWriter() {
    return binding.default(
        withScriptQuery(new URL('./rentnerpdf_wasm_bg.wasm', import.meta.url)),
    )
}

/** The PDF that `produce` gets from an engine with the fonts of a layout. */
function writePdf(
    produce: (engine: WasmEngine) => Uint8Array,
    fonts: LayoutBytes['fonts'] = [],
    fontFallback: ViewerLayoutInput['fontFallback'] = [],
): Blob {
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
        return new Blob([produce(engine) as Uint8Array<ArrayBuffer>], {
            type: 'application/pdf',
        })
    } finally {
        engine.free()
    }
}

// Reuse the immutable layout snapshot so asynchronous user components never
// run twice.
async function exportLayout(layout: ViewerLayoutInput): Promise<Blob> {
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
async function writeParts(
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
async function supplyStandardFonts(viewer: ViewerExports): Promise<boolean> {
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
async function supplyImageModule(): Promise<boolean> {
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
            instance = undefined
        post({ type: 'failed', error: toWorkerError(error) })
    })
})
