// The asset buffers of a render (D-06): image bytes, SVG markup, letterhead
// PDFs and attachments travel next to the document, which references them
// by index. Both the IR encoder and the React path's per-render registry
// collect them here.
import type {
    AttachmentSource,
    ImageSource,
    SvgSource,
} from '../ir/Types/input.ts'

const utf8 = new TextEncoder()

/** Whether `value` is file bytes: a `Uint8Array` (or `Buffer`) or an `ArrayBuffer`. */
export const isImageSource = (value: unknown): value is ImageSource =>
    value instanceof Uint8Array || value instanceof ArrayBuffer

/** Whether `value` is an attachment's content: bytes or a string. */
export const isAttachmentSource = (value: unknown): value is AttachmentSource =>
    typeof value === 'string' || isImageSource(value)

const bytesOf = (source: SvgSource): Uint8Array =>
    typeof source === 'string'
        ? utf8.encode(source)
        : source instanceof Uint8Array
          ? source
          : new Uint8Array(source)

/**
 * Collects asset buffers; the same buffer object, or the same SVG string,
 * gets one index.
 */
export class Assets {
    readonly buffers: Uint8Array[] = []
    readonly #indices = new Map<SvgSource, number>()

    index(source: SvgSource): number {
        let index = this.#indices.get(source)
        if (index === undefined) {
            index = this.buffers.length
            this.buffers.push(bytesOf(source))
            this.#indices.set(source, index)
        }
        return index
    }

    /** Adds a buffer that no other node shares; returns its index. */
    push(buffer: Uint8Array): number {
        this.buffers.push(buffer)
        return this.buffers.length - 1
    }

    /**
     * Adds an attachment's content as a buffer of its own: the engine
     * embeds it as it is, even when a node shows the same bytes.
     */
    attachment(source: AttachmentSource): number {
        return this.push(bytesOf(source))
    }
}
