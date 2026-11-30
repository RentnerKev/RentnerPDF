import type { Scenario } from '../../scenarios/Types/scenario.ts'

export type LibraryId = 'react-pdf' | 'pdfmake'

export interface FontFile {
    readonly path: string
    readonly bytes: Uint8Array
}

/** Inputs shared by every adapter, so all libraries embed the same files. */
export interface Assets {
    readonly fonts: { readonly regular: FontFile; readonly bold: FontFile }
    readonly logo: {
        readonly png: Uint8Array
        readonly widthPt: number
        readonly heightPt: number
    }
}

export interface Renderer {
    render(scenario: Scenario): Promise<Uint8Array>
}

export interface Adapter {
    /** One-time, idiomatic setup such as font registration (warm instance). */
    setup(assets: Assets): Promise<Renderer>
}

export interface Library {
    readonly id: LibraryId
    /** npm package whose version and install size are reported. */
    readonly packageName: string
    /** Loads only this library, so a child process never pays for the others. */
    load(): Promise<Adapter>
}
