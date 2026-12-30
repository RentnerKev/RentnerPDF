// The asset buffers of a render (D-06): image bytes, SVG markup, letterhead
// PDFs and attachments travel next to the document, which references them
// by index. Both the IR encoder and the React path's per-render registry
// collect them here.
import { FILE, isFileSource } from '../ir/file-source.ts'
import type {
    AttachmentSource,
    FileSource,
    PdfSource,
} from '../ir/Types/input.types.ts'
import { utf8Encoder } from './bytes.ts'
import { brokenDataUrl, dataUrlBytes, isDataUrl } from './data-url.ts'
import { readFileSource } from './files.ts'

/** The content of a file as it goes into a buffer. */
type FileContent = Exclude<AttachmentSource, FileSource>

/** Whether `value` is file bytes: a `Uint8Array` (or `Buffer`) or an `ArrayBuffer`. */
export function isFileBytes(value: unknown): value is PdfSource {
    return value instanceof Uint8Array || value instanceof ArrayBuffer
}

/** Whether `value` is an attachment's content: bytes or a string. */
export function isAttachmentSource(value: unknown): value is FileContent {
    return typeof value === 'string' || isFileBytes(value)
}

/** The messages for an invalid `src`, shared by the IR encoder and the React path. */
export const sourceMessages = {
    image: "image src must be the image bytes (Uint8Array or ArrayBuffer), a data URL with them or file('logo.png') for a file of your project; fetch other URLs before rendering",
    svg: "svg src must be SVG markup, the bytes of an SVG file (Uint8Array or ArrayBuffer), a data URL with them or file('logo.svg') for a file of your project; fetch other URLs before rendering",
    background:
        "background must be SVG markup, the bytes of an image or SVG file (Uint8Array or ArrayBuffer), a data URL with them or file('paper.png') for a file of your project; fetch other URLs before rendering, and use a class such as bg-slate-100 for a color",
    letterhead:
        "letterhead src must be the bytes of a PDF file (Uint8Array or ArrayBuffer) or file('letterhead.pdf')",
    attachment:
        "attachment src must be the file's bytes (Uint8Array or ArrayBuffer), file('terms.pdf') or a string",
} as const

/** How the content of a `data:` URL looks for each node. */
const dataUrlExamples = {
    image: 'data:image/png;base64,…',
    svg: 'data:image/svg+xml;base64,…" or "data:image/svg+xml,%3Csvg…',
    background: 'data:image/png;base64,…" or "data:image/svg+xml,%3Csvg…',
} as const

/**
 * Collects asset buffers; the same buffer object, or the same string of an
 * image or SVG, gets one index.
 */
export class Assets {
    readonly buffers: Uint8Array[] = []
    readonly #indices = new Map<unknown, number>()
    /** The bytes of every `file()` by its path. */
    #files?: Map<string, Uint8Array>
    readonly #transfer?: ArrayBuffer[]

    constructor(transfer?: ArrayBuffer[]) {
        this.#transfer = transfer
    }

    /**
     * The bytes of a `file()`, which is read once however often the document
     * has it; anything else stays as it is. `name` starts the message of the
     * error that `invalid` makes.
     */
    read<T>(
        source: T | FileSource,
        name: string,
        invalid: (message: string) => Error,
    ): T | Uint8Array {
        if (!isFileSource(source)) return source
        const files = (this.#files ??= new Map())
        const path = String(source[FILE])
        let bytes = files.get(path)
        if (bytes === undefined) {
            bytes = readFileSource(source, (message) =>
                invalid(`${name}: ${message}`),
            )
            files.set(path, bytes)
        }
        return bytes
    }

    /** The index of a file, such as the PDF of a letterhead, or of SVG markup. */
    index(source: FileContent): number {
        let index = this.#indices.get(source)
        if (index === undefined) {
            index = this.#pushSource(source)
            this.#indices.set(source, index)
        }
        return index
    }

    /**
     * The index of the `src` of an image or SVG node, or of the `background`
     * of any other: file bytes, a `file()`, a `data:` URL or SVG markup.
     * `invalid` makes the error for anything else.
     */
    picture(
        node: 'image' | 'svg' | 'background',
        given: unknown,
        invalid: (message: string) => Error,
    ): number {
        const name = node === 'background' ? node : `${node} src`
        const source = this.read(given, name, invalid)
        if (isFileBytes(source)) return this.index(source)
        // Most strings are SVG markup, so that comes first.
        if (typeof source === 'string') {
            if (node !== 'image' && /^\s*</.test(source))
                return this.index(source)
            if (isDataUrl(source)) {
                const added = this.#indices.get(source)
                if (added !== undefined) return added
                const bytes = dataUrlBytes(source)
                if (bytes === undefined)
                    throw invalid(brokenDataUrl(name, dataUrlExamples[node]))
                const index = this.pushOwned(bytes)
                this.#indices.set(source, index)
                return index
            }
        }
        // Anything else is a path or a URL, which nothing loads.
        throw invalid(sourceMessages[node])
    }

    /** Adds a fresh encoder buffer that can be transferred to a worker. */
    pushOwned(buffer: Uint8Array<ArrayBuffer>): number {
        this.#transfer?.push(buffer.buffer)
        this.buffers.push(buffer)
        return this.buffers.length - 1
    }

    #pushSource(source: FileContent): number {
        if (typeof source === 'string') {
            return this.pushOwned(utf8Encoder().encode(source))
        }
        const bytes =
            source instanceof Uint8Array ? source : new Uint8Array(source)
        // A worker gets a copy made now, when the document is encoded: a
        // render that waits for the worker sends the bytes as they were,
        // even if the caller reuses or transfers its buffer. The copy holds
        // only the view's bytes (a clone would take the whole buffer behind
        // a view into a larger one, such as a pooled Node.js `Buffer`), and
        // the encoder owns it, so it is transferred.
        if (this.#transfer !== undefined) {
            return this.pushOwned(new Uint8Array(bytes))
        }
        // The engines on this thread read the caller's bytes as they are.
        this.buffers.push(bytes)
        return this.buffers.length - 1
    }

    /**
     * Adds an attachment's content as a buffer of its own: the engine
     * embeds it as it is, even when a node shows the same bytes.
     */
    attachment(source: FileContent): number {
        return this.#pushSource(source)
    }
}
