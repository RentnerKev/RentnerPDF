// The WebAssembly instances of the worker and what they pass to it.
import { engineError } from '../engine/errors.ts'
import { decodeImage } from './image-module.ts'
import type {
    LayoutExports,
    ModuleExports,
    PdfExports,
    ViewerExports,
    WriterExports,
} from './Types/worker.types.ts'
import { prepareModule } from './worker-assets.ts'

declare const WebAssembly: {
    Instance: new (
        module: object,
        imports: { images: { decode: (...image: number[]) => number } },
    ) => { exports: PdfExports | LayoutExports | WriterExports }
    Module: new (bytes: ArrayBuffer) => object
}

// Statuses that callers handle themselves; `check` names the others.
export const passwordRequired = 2
export const formFontRequired = 11
export const formGlyphMissing = 12
export const formShapingRequired = 15

export function check(status: number): void {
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

export function write(viewer: ModuleExports, bytes: Uint8Array): void {
    const ptr = viewer.rpdf_viewer_input(bytes.byteLength) >>> 0
    if (!ptr)
        throw engineError('LIMIT_EXCEEDED', 'Cannot allocate PDF viewer input')
    new Uint8Array(viewer.memory.buffer, ptr, bytes.byteLength).set(bytes)
}

export function viewerModule(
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

export function acquireInstance(compiled: object): ViewerExports {
    if (instance?.module === compiled) {
        instance.exports.rpdf_viewer_close()
        return instance.exports
    }
    const exports = instantiate<ViewerExports>(compiled)
    instance = { module: compiled, exports }
    return exports
}

export function instantiate<Exports extends ModuleExports>(
    compiled: object,
): Exports {
    const { exports } = new WebAssembly.Instance(compiled, {
        images: {
            decode: (...image) => decodeImage(exports as PdfExports, image),
        },
    })
    if (exports.rpdf_viewer_abi_version?.() !== 10)
        throw new Error('Incompatible RentnerPDF viewer WebAssembly interface')
    return exports as ModuleExports as Exports
}

/** Drops the instance of the open document after a trap. */
export function dropInstance(): void {
    instance = undefined
}

export function readContent<T>(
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

export function copyBytes(bytes: Uint8Array): Uint8Array {
    return bytes.slice()
}
