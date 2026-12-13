// Bundled as a dedicated module worker next to the two viewer binaries.
import { defaultFontFiles, readFontFiles } from '../engine/default-fonts.ts'
import { engineError, withEngineErrorData } from '../engine/errors.ts'
import * as binding from '../wasm/abi.ts'
import { compile } from '../wasm/instance.ts'
import { toWorkerError } from '../worker/protocol.ts'
import type { ViewerRequest, ViewerResponse } from './Types/protocol.ts'
import type {
    PdfPageContent,
    PdfPageFrame,
    PdfOutlineItem,
    PdfFormValues,
} from './Types/viewer.ts'

interface ViewerExports {
    readonly memory: { readonly buffer: ArrayBuffer }
    rpdf_viewer_abi_version(): number
    rpdf_viewer_take_missing(): number
    rpdf_viewer_input(length: number): number
    rpdf_viewer_outline(): number
    rpdf_viewer_page_count(): number
    rpdf_viewer_page_width(index: number): number
    rpdf_viewer_page_height(index: number): number
    rpdf_viewer_page_content(index: number): number
    rpdf_viewer_content_ptr(): number
    rpdf_viewer_content_len(): number
    rpdf_viewer_release_content(): void
    rpdf_viewer_render(index: number, scale: number): number
    rpdf_viewer_frame_width(): number
    rpdf_viewer_frame_height(): number
    rpdf_viewer_frame_ptr(): number
    rpdf_viewer_release_frame(): void
}

interface PdfExports extends ViewerExports {
    rpdf_viewer_open(): number
    rpdf_viewer_password(): number
    rpdf_viewer_is_encrypted(): number
    rpdf_viewer_fill(): number
}

interface LayoutExports extends ViewerExports {
    rpdf_viewer_add_font(): number
    rpdf_viewer_add_asset(): number
    rpdf_viewer_open_layout(): number
}

declare const WebAssembly: {
    Instance: new (module: object) => { exports: PdfExports | LayoutExports }
    Module: new (bytes: ArrayBuffer) => object
}
declare const self: {
    addEventListener(
        type: 'message',
        handle: (event: {
            data: ViewerRequest
            origin: string
            source: unknown
        }) => void,
    ): void
    postMessage(reply: ViewerResponse, transfer: ArrayBuffer[]): void
}

// Only the dedicated worker's owner may supply documents. Never listen to
// window.postMessage if a page accidentally imports the worker bundle.
if ('window' in globalThis)
    throw new Error('The PDF viewer worker requires a dedicated worker scope')

// These paths are relative to the shipped wasm/pkg/rentnerpdf_viewer.js.
// Static URLs also let the application's bundler assign hashed filenames.
const script = new URL(import.meta.url)
function withScriptQuery(url: URL): URL {
    if (script.search && !url.search) url.search = script.search
    return url
}
const viewerUrl = withScriptQuery(
    new URL('./rentnerpdf_viewer.wasm', import.meta.url),
)

const layoutUrl = withScriptQuery(
    new URL('./rentnerpdf_viewer_layout.wasm', import.meta.url),
)

let preparing: Promise<object> | undefined

function loadFonts(): Promise<Uint8Array[]> {
    const files = {
        'NotoSans-Regular.ttf': new URL(
            '../../fonts/NotoSans-Regular.ttf',
            import.meta.url,
        ),
        'NotoSans-Bold.ttf': new URL(
            '../../fonts/NotoSans-Bold.ttf',
            import.meta.url,
        ),
        'NotoSans-Italic.ttf': new URL(
            '../../fonts/NotoSans-Italic.ttf',
            import.meta.url,
        ),
        'NotoSans-BoldItalic.ttf': new URL(
            '../../fonts/NotoSans-BoldItalic.ttf',
            import.meta.url,
        ),
    }
    return readFontFiles(
        defaultFontFiles.map((name) => withScriptQuery(files[name])),
    )
}

function check(status: number): void {
    switch (status) {
        case 0:
            return
        case 1:
            throw engineError('INVALID_DOCUMENT', 'Invalid PDF')
        case 2:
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
        default:
            throw engineError(
                'INTERNAL',
                `Unexpected PDF viewer status ${status}`,
            )
    }
}

function write(viewer: ViewerExports, bytes: Uint8Array): void {
    const ptr = viewer.rpdf_viewer_input(bytes.byteLength) >>> 0
    if (!ptr)
        throw engineError('LIMIT_EXCEEDED', 'Cannot allocate PDF viewer input')
    new Uint8Array(viewer.memory.buffer, ptr, bytes.byteLength).set(bytes)
}

function viewerModule(layout: boolean, cachedModule?: object): Promise<object> {
    // The owner can return the module this worker compiled. Never interpret
    // message data as a module URL, a response, or raw WebAssembly bytes.
    if (cachedModule !== undefined) {
        if (!(cachedModule instanceof WebAssembly.Module))
            throw new TypeError('Invalid cached PDF viewer module')
        return Promise.resolve(cachedModule)
    }
    return layout ? compile(layoutUrl) : (preparing ?? compile(viewerUrl))
}

async function open({
    source,
    cachedModule,
    password,
    partial,
}: Extract<ViewerRequest, { type: 'open' }>): Promise<
    ViewerExports | undefined
> {
    const [compiled, fonts, pdf] = await Promise.all([
        viewerModule('layout' in source, cachedModule),
        'layout' in source ? loadFonts() : Promise.resolve([]),
        'pdf' in source ? source.pdf.arrayBuffer() : Promise.resolve(undefined),
    ])
    const viewer = new WebAssembly.Instance(compiled).exports
    if (viewer.rpdf_viewer_abi_version?.() !== 3)
        throw new Error('Incompatible RentnerPDF viewer WebAssembly interface')
    if ('layout' in source) {
        if (!('rpdf_viewer_open_layout' in viewer))
            throw new Error('Expected the layout viewer module')
        for (const font of fonts) {
            write(viewer, font)
            check(viewer.rpdf_viewer_add_font())
        }
        for (const asset of source.layout.assets) {
            write(viewer, asset)
            check(viewer.rpdf_viewer_add_asset())
        }
        write(viewer, source.layout.ir)
        check(viewer.rpdf_viewer_open_layout())
    } else if (pdf) {
        if (!('rpdf_viewer_open' in viewer))
            throw new Error('Expected the PDF viewer module')
        if (password !== undefined) {
            if (password.length > 4096)
                throw new RangeError('PDF password is too long')
            const bytes = new TextEncoder().encode(password)
            write(viewer, bytes)
            bytes.fill(0)
            check(viewer.rpdf_viewer_password())
        }
        write(viewer, new Uint8Array(pdf))
        const status = viewer.rpdf_viewer_open()
        const missing = viewer.rpdf_viewer_take_missing() >>> 0
        if (partial && (missing || status)) {
            self.postMessage(
                {
                    type: 'missing',
                    id: missing,
                    cachedModule: cachedModule ? undefined : compiled,
                },
                [],
            )
            return undefined
        }
        if (status === 2) {
            self.postMessage(
                {
                    type: 'locked',
                    cachedModule: cachedModule ? undefined : compiled,
                },
                [],
            )
            return undefined
        }
        check(status)
    }

    const sizes = new Float64Array(viewer.rpdf_viewer_page_count() * 2)
    for (let i = 0; i < sizes.length; i += 2) {
        sizes[i] = viewer.rpdf_viewer_page_width(i / 2)
        sizes[i + 1] = viewer.rpdf_viewer_page_height(i / 2)
    }
    self.postMessage(
        {
            type: 'opened',
            encrypted:
                'rpdf_viewer_is_encrypted' in viewer &&
                Boolean(viewer.rpdf_viewer_is_encrypted()),
            sizes,
            cachedModule: cachedModule ? undefined : compiled,
        },
        [sizes.buffer],
    )
    return viewer
}

function readFrame(viewer: ViewerExports): PdfPageFrame {
    try {
        const width = viewer.rpdf_viewer_frame_width()
        const height = viewer.rpdf_viewer_frame_height()
        const ptr = viewer.rpdf_viewer_frame_ptr() >>> 0
        if (!ptr || !width || !height)
            throw new Error('Missing PDF viewer frame')
        // The WASM memory is not transferable. Copy the frame once, then
        // release it before the worker takes the next request.
        const pixels = new Uint8ClampedArray(
            viewer.memory.buffer,
            ptr,
            width * height * 4,
        )
        return { width, height, rgba: pixels.slice() }
    } finally {
        viewer.rpdf_viewer_release_frame()
    }
}

function readContent<T>(
    viewer: ViewerExports,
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
    return JSON.parse(new TextDecoder().decode(bytes)) as T
}

// Two little-endian lengths per pair. Reserve no more than the native
// input budget, even if an application passes an unbounded string.
function fill(viewer: ViewerExports, values: PdfFormValues): Blob {
    if (
        !('rpdf_viewer_fill' in viewer) ||
        typeof viewer.rpdf_viewer_fill !== 'function'
    )
        throw new Error('Cannot fill a direct layout')
    const encoder = new TextEncoder()
    const bytes = new Uint8Array(1024 * 1024)
    const lengths = new DataView(bytes.buffer)
    let offset = 0
    for (const entry of Object.entries(values)) {
        for (const value of entry) {
            if (typeof value !== 'string')
                throw new TypeError('Expected a PDF form string')
            const { read, written } = encoder.encodeInto(
                value,
                bytes.subarray(offset + 4),
            )
            if (
                read !== value.length ||
                written > 65536 ||
                offset + 4 > bytes.length
            )
                throw engineError(
                    'LIMIT_EXCEEDED',
                    'PDF form edit limit exceeded',
                )
            lengths.setUint32(offset, written, true)
            offset += 4 + written
        }
    }
    write(viewer, bytes.subarray(0, offset))
    check(viewer.rpdf_viewer_fill())
    return readContent(
        viewer,
        (data) => new Blob([data], { type: 'application/pdf' }),
    )
}

// Only a print or download of a direct layout needs the PDF writer. Reuse
// the immutable layout snapshot so asynchronous user components never run twice.
async function exportLayout({
    layout,
}: Extract<ViewerRequest, { type: 'export' }>): Promise<Blob> {
    const [fonts] = await Promise.all([
        loadFonts(),
        binding.default(
            withScriptQuery(
                new URL('./rentnerpdf_wasm_bg.wasm', import.meta.url),
            ),
        ),
    ])
    const values = binding.createWasmValues(binding, {
        engineError,
        withEngineErrorData,
    })
    const options = new binding.EngineOptions()
    options.setLimit('maxInputBytes', 32 * 1024 * 1024)
    options.setLimit('maxAssetBytes', 128 * 1024 * 1024)
    const engine = values.instantiateEngine(
        options,
        fonts.map((font) => [font, true] as const),
    )
    try {
        return new Blob(
            [
                engine.render(
                    layout.ir,
                    layout.assets,
                ) as Uint8Array<ArrayBuffer>,
            ],
            { type: 'application/pdf' },
        )
    } finally {
        engine.free()
    }
}

let viewer: ViewerExports | undefined
let partialFile = false

function needsData(reader: ViewerExports, status: number): boolean {
    const id = reader.rpdf_viewer_take_missing() >>> 0
    if (partialFile && (id || status)) {
        self.postMessage({ type: 'missing', id }, [])
        return true
    }
    check(status)
    return false
}
async function answer(request: ViewerRequest): Promise<void> {
    if (request.type === 'prepare') {
        // Compilation can overlap a remote PDF download. Only 'open' replies
        // to the owner, including when this speculative request failed.
        preparing ??= compile(viewerUrl)
        await preparing.catch(() => undefined)
        return
    }
    if (request.type === 'open') {
        partialFile = request.partial === true
        viewer = await open(request)
        return
    }
    if (!viewer) throw new Error('PDF viewer has no open document')
    if (request.type === 'content') {
        if (needsData(viewer, viewer.rpdf_viewer_page_content(request.index)))
            return
        self.postMessage(
            {
                type: 'content',
                content: readContent(viewer, json<PdfPageContent>),
            },
            [],
        )
        return
    }
    if (request.type === 'outline') {
        if (needsData(viewer, viewer.rpdf_viewer_outline())) return
        self.postMessage(
            {
                type: 'outline',
                items: readContent(viewer, json<readonly PdfOutlineItem[]>),
            },
            [],
        )
        return
    }
    if (request.type === 'fill') {
        self.postMessage(
            { type: 'exported', pdf: fill(viewer, request.values) },
            [],
        )
        return
    }
    if (request.type === 'export') {
        self.postMessage(
            { type: 'exported', pdf: await exportLayout(request) },
            [],
        )
        return
    }
    if (
        needsData(
            viewer,
            viewer.rpdf_viewer_render(request.index, request.scale),
        )
    )
        return
    const frame = readFrame(viewer)
    self.postMessage({ type: 'rendered', frame }, [frame.rgba.buffer])
}

self.addEventListener('message', (event) => {
    // Dedicated worker messages normally have an empty origin and no
    // Window/MessagePort source. Reject an unexpected sender or origin.
    if (
        event.source != null ||
        (event.origin !== '' && event.origin !== script.origin)
    )
        return
    if (
        event.data?.type !== 'prepare' &&
        event.data?.type !== 'open' &&
        event.data?.type !== 'render' &&
        event.data?.type !== 'content' &&
        event.data?.type !== 'fill' &&
        event.data?.type !== 'outline' &&
        event.data?.type !== 'export'
    )
        return
    void answer(event.data).catch((error: unknown) => {
        self.postMessage({ type: 'failed', error: toWorkerError(error) }, [])
    })
})
