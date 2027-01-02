import type {
    BackendEncryption,
    BackendInvoiceFile,
    BackendRenderResult,
    BackendSettings,
    BackendWarning,
    BackendDebugPath,
    EncodedDocument,
    EncodedMarkup,
} from '../../engine/Types/backend.types.ts'
import type { WasmModuleSource } from '../../wasm/Types/binding.types.ts'

/** Marks the messages of this protocol and its version. */
export type WorkerProtocol = 'rentnerpdf-worker/1'

/** The files of the package that its own render worker loads, as URLs. */
export interface WorkerEngineFiles {
    readonly module: string
    /** Loaded once a document needs them; in the order of `dictionaryFiles`. */
    readonly dictionaries: readonly string[]
    readonly fonts: readonly string[]
}

/** What the worker needs to create its engine; plain data `postMessage` clones. */
export interface WorkerEngineInit {
    readonly settings: BackendSettings
    /** Whether the worker registers the bundled Noto Sans fonts. */
    readonly defaultFont: boolean
    /**
     * `EngineOptions.wasmModule`; a URL as its string, resolved against
     * the page.
     */
    readonly wasmModule?: Exclude<WasmModuleSource, URL>
    /** `EngineOptions.assetBaseUrl`, resolved against the page. */
    readonly assetBaseUrl?: string
    /** Only for the worker of the package. */
    readonly files?: WorkerEngineFiles
}

/** What a request to render says about its answer. */
interface WorkerRenderSettings {
    /** `renderDetailed` (page count, warnings, diagnostics) or `render`. */
    readonly detailed: boolean
    /**
     * The request of a live preview (`renderPreview`). A worker of an older
     * version renders the PDF, which a preview shows as well.
     */
    readonly preview?: string
    /**
     * Whether the page wants `progress` messages while the document renders.
     * A worker of an older version sends none.
     */
    readonly progress?: boolean
}

/** What the page asks the worker to do. */
export type WorkerRequestBody =
    | { readonly type: 'init'; readonly init: WorkerEngineInit }
    | (WorkerRenderSettings & {
          readonly type: 'render'
          readonly document: EncodedDocument
      })
    | (WorkerRenderSettings & {
          readonly type: 'renderMarkup'
          /** What React rendered on the page, with copies of its assets. */
          readonly markup: EncodedMarkup
      })
    | {
          readonly type: 'markupDebugPaths'
          readonly markup: Uint8Array
      }
    | {
          readonly type: 'registerFont'
          /** A copy of the caller's font file. */
          readonly font: Uint8Array
      }
    | {
          readonly type: 'exportPages'
          /** A copy of the caller's PDF. */
          readonly source: Uint8Array
          /** The first page, the last page and the rotation of every entry. */
          readonly pages: number[]
      }
    | {
          readonly type: 'mergePdfs'
          /** Copies of the caller's PDFs. */
          readonly sources: Uint8Array[]
          /** Which pages of which source follow, as in `Backend.mergePdfs`. */
          readonly parts: number[]
      }
    | {
          readonly type: 'encryptPdf'
          /** The PDF that the worker wrote before. */
          readonly source: Uint8Array
          readonly encryption: BackendEncryption
      }
    | {
          readonly type: 'getInvoiceFile'
          /** A copy of the caller's PDF. */
          readonly source: Uint8Array
      }

/** A request as it is posted: the body with the protocol and its id. */
export type WorkerRequest = WorkerRequestBody & {
    readonly protocol: WorkerProtocol
    readonly id: number
}

/** An error as it crosses back to the page. */
export interface WorkerError {
    readonly name: string
    readonly message: string
    readonly stack?: string
    /**
     * The engine error data of an engine error (`EngineErrorData`: code,
     * message, path and details), passed on unchecked; the page checks it.
     */
    readonly rentnerpdf?: object
}

/** A successful answer. */
export type WorkerReply =
    | {
          readonly type: 'ready'
          /** The worker engine's version (`Engine.version`). */
          readonly version: string
          readonly themeWarnings: readonly BackendWarning[]
          /**
           * Whether the worker answers `exportPages` and `mergePdfs`. One of
           * an older version does not say so and would leave the request
           * unanswered.
           */
          readonly exportsPages?: boolean
          /**
           * Whether the worker answers `getInvoiceFile`. One of an older
           * version does not say so.
           */
          readonly readsInvoices?: boolean
          /**
           * Whether the worker answers `encryptPdf`. One of an older version
           * does not say so.
           */
          readonly encryptsPdfs?: boolean
          /**
           * Whether the worker answers `renderMarkup` and `markupDebugPaths`.
           * One of an older version does not say so.
           */
          readonly rendersMarkup?: boolean
      }
    | { readonly type: 'rendered'; readonly pdf: Uint8Array }
    | {
          readonly type: 'invoiceFile'
          /** The invoice of the PDF, absent without one; its XML is transferred. */
          readonly file?: BackendInvoiceFile
      }
    | {
          readonly type: 'renderedDetailed'
          readonly result: BackendRenderResult
      }
    | {
          readonly type: 'markupDebugPaths'
          readonly paths: readonly BackendDebugPath[]
      }
    | { readonly type: 'fontRegistered' }

/**
 * The progress of the render request with the same `id`, before its answer,
 * as the backend reports it (`BackendProgress`).
 */
export interface WorkerProgress {
    readonly type: 'progress'
    readonly stage: number
    readonly page: number
    readonly pages: number
    readonly fraction: number
}

/** The worker's answer to the request with the same `id`, or its progress. */
export type WorkerResponse = (
    | WorkerReply
    | WorkerProgress
    | { readonly type: 'failed'; readonly error: WorkerError }
) & {
    readonly protocol: WorkerProtocol
    readonly id: number
}
