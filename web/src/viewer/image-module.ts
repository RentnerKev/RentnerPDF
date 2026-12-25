// JPEG 2000 and JBIG2 images are rare, so their decoders have a WebAssembly
// module of their own. The reader calls it through an import while it draws.

type Memory = { readonly buffer: ArrayBuffer }

/** What the reader exports for its images. */
export interface ImageReader {
    readonly memory: Memory
    /** The place for a decoded image of this length, or 0 without memory. */
    rpdf_viewer_image(length: number): number
}

interface ImageExports {
    readonly memory: Memory
    rpdf_images_abi_version(): number
    rpdf_images_input(length: number): number
    /** The length of the decoded image, or 0 without one. */
    rpdf_images_decode(
        format: number,
        length: number,
        ...settings: number[]
    ): number
    rpdf_images_output(): number
    rpdf_images_release(): void
}

declare const WebAssembly: {
    Instance: new (module: object) => { exports: ImageExports }
}

let decoder: ImageExports | undefined
let isRequested = false

/** Whether a page had an image for the module since the last call. */
export function lacksImageModule(): boolean {
    const isMissing = isRequested && !decoder
    isRequested = false
    return isMissing
}

export function useImageModule(compiled: object): void {
    const { exports } = new WebAssembly.Instance(compiled)
    if (exports.rpdf_images_abi_version?.() !== 1)
        throw new Error('Incompatible RentnerPDF image WebAssembly interface')
    decoder = exports
}

function view({ buffer }: Memory, start: number, length: number) {
    return new Uint8Array(buffer, start >>> 0, length >>> 0)
}

/**
 * The import of the reader: decodes an image from its memory into the place
 * that it provides. Returns 0 for an image that stays undecoded.
 */
export function decodeImage(
    reader: ImageReader,
    [
        format = 0,
        data = 0,
        dataLength = 0,
        globals = 0,
        globalsLength = 0,
        ...settings
    ]: readonly number[],
): number {
    if (!decoder) {
        isRequested = true
        return 0
    }
    const { memory } = decoder
    const input = decoder.rpdf_images_input(dataLength + globalsLength)
    if (!input) return 0
    // A call into a module can move its memory, so each view is made anew.
    view(memory, input, dataLength).set(view(reader.memory, data, dataLength))
    view(memory, input + dataLength, globalsLength).set(
        view(reader.memory, globals, globalsLength),
    )
    const length = decoder.rpdf_images_decode(format, dataLength, ...settings)
    const output = length && reader.rpdf_viewer_image(length)
    if (output)
        view(reader.memory, output, length).set(
            view(memory, decoder.rpdf_images_output(), length),
        )
    decoder.rpdf_images_release()
    return output ? 1 : 0
}
