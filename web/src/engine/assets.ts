// The asset buffers of a render (D-06): image bytes, SVG markup, letterhead
// PDFs and attachments travel next to the document, which references them
// by index. Both the IR encoder and the React path's per-render registry
// collect them here.
import type {
    AttachmentSource,
    ImageSource,
    SvgSource,
} from '../ir/Types/input.ts'
import { utf8Encoder } from './bytes.ts'

/** Whether `value` is file bytes: a `Uint8Array` (or `Buffer`) or an `ArrayBuffer`. */
export const isImageSource = (value: unknown): value is ImageSource =>
    value instanceof Uint8Array || value instanceof ArrayBuffer

/** Whether `value` is an attachment's content: bytes or a string. */
export const isAttachmentSource = (value: unknown): value is AttachmentSource =>
    typeof value === 'string' || isImageSource(value)

/** Whether `value` is SVG markup (a string) or the bytes of an SVG file. */
export const isSvgSource = (value: unknown): value is SvgSource =>
    typeof value === 'string' || isImageSource(value)

/** The messages for an invalid `src`, shared by the IR encoder and the React path. */
export const sourceMessages = {
    image: 'image src must be the image bytes (Uint8Array or ArrayBuffer); read files or fetch URLs before rendering',
    svg: 'svg src must be SVG markup (a string) or the bytes of an SVG file (Uint8Array or ArrayBuffer)',
    letterhead:
        'letterhead src must be the bytes of a PDF file (Uint8Array or ArrayBuffer)',
    attachment:
        "attachment src must be the file's bytes (Uint8Array or ArrayBuffer) or a string",
} as const

/**
 * Collects asset buffers; the same buffer object, or the same SVG string,
 * gets one index.
 */
export class Assets {
    readonly buffers: Uint8Array[] = []
    readonly #indices = new Map<SvgSource, number>()
    readonly #transfer?: ArrayBuffer[]

    constructor(transfer?: ArrayBuffer[]) {
        this.#transfer = transfer
    }

    index(source: SvgSource): number {
        let index = this.#indices.get(source)
        if (index === undefined) {
            index = this.#pushSource(source)
            this.#indices.set(source, index)
        }
        return index
    }

    /** Adds a fresh encoder buffer that can be transferred to a worker. */
    pushOwned(buffer: Uint8Array<ArrayBuffer>): number {
        this.#transfer?.push(buffer.buffer)
        this.buffers.push(buffer)
        return this.buffers.length - 1
    }

    #pushSource(source: SvgSource): number {
        if (typeof source === 'string') {
            return this.pushOwned(utf8Encoder().encode(source))
        }
        const bytes =
            source instanceof Uint8Array ? source : new Uint8Array(source)
        // A worker would get a clone of the whole buffer behind a view into
        // a larger one (a pooled Node.js `Buffer`, say): it gets a copy of
        // the view's bytes instead, which the encoder owns.
        const { buffer } = bytes
        if (
            this.#transfer !== undefined &&
            buffer instanceof ArrayBuffer &&
            (bytes.byteOffset !== 0 || bytes.byteLength !== buffer.byteLength)
        ) {
            return this.pushOwned(new Uint8Array(bytes))
        }
        // Keep caller-owned bytes out of the transfer list, including views
        // that cover the entire buffer.
        this.buffers.push(bytes)
        return this.buffers.length - 1
    }

    /**
     * Adds an attachment's content as a buffer of its own: the engine
     * embeds it as it is, even when a node shows the same bytes.
     */
    attachment(source: AttachmentSource): number {
        return this.#pushSource(source)
    }
}
