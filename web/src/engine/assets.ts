// The asset buffers of a render (D-06): image bytes, SVG markup and
// letterhead PDFs travel next to the document, which references them by
// index. Both the IR encoder and the React path's per-render registry
// collect them here.
import type { ImageSource, SvgSource } from '../ir/Types/input.ts'

const utf8 = new TextEncoder()

/** Whether `value` is file bytes: a `Uint8Array` (or `Buffer`) or an `ArrayBuffer`. */
export const isImageSource = (value: unknown): value is ImageSource =>
    value instanceof Uint8Array || value instanceof ArrayBuffer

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
            this.buffers.push(
                typeof source === 'string'
                    ? utf8.encode(source)
                    : source instanceof Uint8Array
                      ? source
                      : new Uint8Array(source),
            )
            this.#indices.set(source, index)
        }
        return index
    }

    /** Adds a buffer that no other node shares; returns its index. */
    push(buffer: Uint8Array): number {
        this.buffers.push(buffer)
        return this.buffers.length - 1
    }
}
