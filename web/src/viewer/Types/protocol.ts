import type { EncodedDocument } from '../../engine/Types/backend.ts'
import type { WorkerError } from '../../worker/Types/protocol.ts'
import type { PdfPageContent, PdfPageFrame } from './viewer.ts'

export type ViewerInput = { pdf: Blob } | { layout: EncodedDocument }

// Each worker owns a single document and processes one request at a time.
export type ViewerRequest =
    | { type: 'prepare' }
    | { type: 'open'; source: ViewerInput; cachedModule?: object }
    | { type: 'render'; index: number; scale: number }
    | { type: 'content'; index: number }
    | { type: 'export'; layout: EncodedDocument }

export type ViewerResponse =
    | {
          type: 'opened'
          sizes: Float64Array<ArrayBuffer>
          cachedModule?: object
      }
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
