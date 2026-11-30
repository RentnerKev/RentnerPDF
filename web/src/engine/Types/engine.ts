import type { Document } from '../../ir/ir.generated.ts'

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
}

export interface Engine {
    /** Renders off the event loop (native: libuv thread pool). */
    render(document: DocumentInput): Promise<Uint8Array>
    /** Renders on the calling thread; for scripts and CLIs. */
    renderSync(document: DocumentInput): Uint8Array
}
