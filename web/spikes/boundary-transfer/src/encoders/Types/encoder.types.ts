import type { IrDocument } from '../../ir/Types/ir.types.ts'
import type { TransferBinding } from '../../bindings/Types/binding.types.ts'

export type CandidateId =
    'json' | 'json-bytes' | 'columnar' | 'binary' | 'msgpack' | 'object'

/** Candidate b: JSON structure plus the columnar data channel. */
export interface ColumnarPayload {
    json: string
    /** UTF-8 bytes of all text cells. */
    text: Uint8Array
    /** Cumulative end offset of each text cell in UTF-16 code units. */
    ends: Uint32Array
    /** All integer cells (minor units) as JavaScript numbers. */
    numbers: Float64Array
}

/** One way to move a document across the boundary. */
export interface Candidate<Payload = unknown> {
    id: CandidateId
    label: string
    /** Reference only: not eligible for shipping (dependency or native-only). */
    reference: boolean
    nativeOnly: boolean
    encode(document: IrDocument): Payload
    /** Copies a payload that aliases a reusable encoder buffer. */
    detach(payload: Payload): Payload
    /** Bytes that cross the boundary (strings counted as UTF-8). */
    bytes(payload: Payload): number
    /** Hands the payload to Rust without decoding it. */
    cross(binding: TransferBinding, payload: Payload): number
    /** Crosses, decodes and consumes; returns the document checksum. */
    decode(binding: TransferBinding, payload: Payload): number
}
