import type { FontFallbackRule } from '../../engine/Types/engine.ts'
import type { PageSelection } from '../../engine/Types/page-export.ts'
import type { WorkerError } from '../../worker/Types/protocol.ts'
import type {
    PdfPageContent,
    PdfPageFrame,
    PdfOutlineItem,
    PdfFormValues,
} from './viewer.ts'

export interface ViewerLayoutInput {
    readonly ir: Blob
    readonly assets: readonly Blob[]
    readonly fonts: readonly Blob[]
    readonly hasDefaultFonts: boolean
    readonly fontFallback: readonly FontFallbackRule[]
}

export type ViewerInput = { pdf: Blob } | { layout: ViewerLayoutInput }

// Each worker owns a single document and processes one request at a time.
export type ViewerRequest =
    | { type: 'prepare'; layout?: boolean }
    | {
          type: 'open'
          source: ViewerInput
          cachedModule?: object
          password?: string
          partial?: boolean
      }
    | { type: 'outline' }
    | {
          type: 'fill'
          values: PdfFormValues
          pages?: readonly PageSelection[]
      }
    | {
          type: 'render'
          index: number
          scale: number
          isTransparent?: boolean
      }
    | { type: 'content'; index: number }
    | {
          type: 'export'
          source: ViewerInput
          pages?: readonly PageSelection[]
      }

export type ViewerResponse =
    | {
          type: 'opened'
          encrypted: boolean
          sizes: Float64Array<ArrayBuffer>
          cachedModule?: object
      }
    | { type: 'locked'; cachedModule?: object }
    | { type: 'missing'; id: number; cachedModule?: object }
    | { type: 'outline'; items: readonly PdfOutlineItem[] }
    | { type: 'rendered'; frame: PdfPageFrame }
    | { type: 'content'; content: PdfPageContent }
    | { type: 'exported'; pdf: Blob }
    | { type: 'failed'; error: WorkerError }

/** Only the dedicated worker surface used by the viewer, independent of lib.dom. */
export interface ViewerWorker {
    addEventListener(
        type: 'message',
        handle: (event: { data: ViewerResponse }) => void,
        options: { once: true },
    ): void
    addEventListener(
        type: 'error' | 'messageerror',
        handle: (event: { message?: string; preventDefault(): void }) => void,
    ): void
    postMessage(request: ViewerRequest, transfer: ArrayBuffer[]): void
    terminate(): void
}
