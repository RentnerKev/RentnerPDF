import type { LibraryId } from '../../adapters/Types/adapter.types.ts'

/** One S8 batch: `measure/mass.ts`. */
export interface MassJob {
    readonly library: LibraryId
    readonly workers: number
    readonly documents: number
    /** Batch indices whose PDFs are written for the correctness gate. */
    readonly samples: readonly number[]
    /** Sample `i` is written to `<outPrefix>-<i>.pdf`. */
    readonly outPrefix: string
    /** Every invoice embeds its Factur-X XML. */
    readonly eInvoice?: boolean
}

/** One S9 level: `measure/concurrency.ts`. */
export interface ConcurrencyJob {
    readonly library: LibraryId
    readonly concurrency: number
    readonly renders: number
    readonly warmup: number
    /** Where the first measured PDF is written for the gate. */
    readonly out: string
}

/** The S13 server: `measure/server.ts`. */
export interface ServerJob {
    readonly library: LibraryId
}

/** What `measure/mass-worker.ts` receives as `workerData`. */
export interface MassWorkerData {
    readonly library: LibraryId
    readonly documents: number
    readonly samples: readonly number[]
    readonly eInvoice: boolean
    /** An `Int32Array` over it holds the next batch index. */
    readonly counter: SharedArrayBuffer
}

/** Messages from a mass worker to the S8 process. */
export type MassWorkerMessage =
    | { readonly type: 'ready' }
    | {
          readonly type: 'sample'
          readonly index: number
          readonly bytes: Uint8Array
      }
    | {
          readonly type: 'done'
          readonly rendered: number
          readonly invalid: number
      }
