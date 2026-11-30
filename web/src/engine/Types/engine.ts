import type { Document } from '../../ir/ir.generated.ts'
import type { RenderResult } from './render-result.ts'

/** An IR document; `v` defaults to the IR version this package writes. */
export type DocumentInput = Omit<Document, 'v'> & { v?: number }

export interface EngineOptions {
    /**
     * TrueType or OpenType font files. The first font's family is the default
     * family; every font also serves as fallback for characters the others
     * lack. A family defined here replaces the bundled font of the same name.
     */
    fonts?: readonly Uint8Array[]
    /**
     * Registers the bundled Noto Sans family (Regular, Bold, Italic, Bold
     * Italic; Latin, Greek, Cyrillic). It is the default family when `fonts`
     * is empty. Defaults to `true`.
     */
    defaultFont?: boolean
    /**
     * Turns the warnings `UNKNOWN_CLASS`, `INVALID_VALUE` and
     * `UNSUPPORTED_CLASS` into `UNSUPPORTED_CLASS` errors. `IGNORED_VARIANT`
     * and `NO_EFFECT` stay warnings, so components shared with a web UI also
     * render in strict mode.
     */
    strict?: boolean
}

export interface Engine {
    /** Renders off the event loop (native: libuv thread pool). */
    render(document: DocumentInput): Promise<Uint8Array>
    /** Renders like `render` and also returns the page count and warnings. */
    renderDetailed(document: DocumentInput): Promise<RenderResult>
    /** Renders on the calling thread; for scripts and CLIs. */
    renderSync(document: DocumentInput): Uint8Array
}
