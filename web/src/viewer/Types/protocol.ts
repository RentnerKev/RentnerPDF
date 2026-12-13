import type { EncodedDocument } from '../../engine/Types/backend.ts'
import type { WorkerError } from '../../worker/Types/protocol.ts'
import type {
    PdfPageContent,
    PdfPageFrame,
    PdfOutlineItem,
    PdfFormValues,
} from './viewer.ts'

export type ViewerInput = { pdf: Blob } | { layout: EncodedDocument }

// Each worker owns a single document and processes one request at a time.
export type ViewerRequest =
    | { type: 'prepare' }
    | {
          type: 'open'
          source: ViewerInput
          cachedModule?: object
          password?: string
          partial?: boolean
      }
    | { type: 'outline' }
    | { type: 'fill'; values: PdfFormValues }
    | { type: 'render'; index: number; scale: number }
    | { type: 'content'; index: number }
    | { type: 'export'; layout: EncodedDocument }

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
