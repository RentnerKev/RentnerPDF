import type { PdfSource } from '../../ir/Types/input.types.ts'
import type { PdfEncryption } from './encryption.types.ts'

/** A clockwise turn in degrees, added to the rotation a page already has. */
export type PageRotation = 0 | 90 | 180 | 270

/**
 * A page of the source PDF or a range of its pages. Indices count from 0 and
 * a range includes both ends.
 */
export type PageSelection =
    | number
    | { readonly pageIndex: number; readonly rotate?: PageRotation }
    | {
          readonly from: number
          readonly to: number
          readonly rotate?: PageRotation
      }

/** Options of `exportPages` and `Engine.exportPages`. */
export interface ExportPagesOptions {
    /**
     * The pages of the new PDF in their order. Each page of the source can
     * appear once.
     *
     * ```ts
     * // The third page turned to the right, then the first two pages.
     * const pages = [{ pageIndex: 2, rotate: 90 }, { from: 0, to: 1 }]
     * ```
     */
    readonly pages: readonly PageSelection[]
    /**
     * Cancels the export: the promise rejects with an `ABORTED` error whose
     * `cause` is the signal's reason. The native engine stops at its next
     * object. A WebAssembly export blocks its thread, so only a signal that
     * aborted before it started stops it.
     */
    readonly signal?: AbortSignal
    /** Protects the new PDF with a password. */
    readonly encryption?: PdfEncryption | undefined
}

/**
 * A PDF to merge: its bytes for all of its pages, or an object with the bytes
 * and a selection of pages.
 */
export type MergeSource =
    | PdfSource
    | {
          readonly pdf: PdfSource
          /** The pages to take in their order; all of them by default. */
          readonly pages?: readonly PageSelection[]
      }

/** Options of `mergePdfs` and `Engine.mergePdfs`. */
export interface MergePdfsOptions {
    /** Cancels the merge, like the signal of `exportPages`. */
    readonly signal?: AbortSignal
    /** Protects the new PDF with a password. */
    readonly encryption?: PdfEncryption | undefined
}
