import type { IrDocument } from '../../ir/Types/ir.types.ts'

export type BackendId = 'native' | 'wasm'

/**
 * Exports shared by the napi-rs addon and the wasm-bindgen module. `object*`
 * exists only natively (direct N-API object conversion, reference only).
 */
export interface TransferBinding {
    jsonCross(json: string): number
    jsonDecode(json: string): number
    /** JSON pre-encoded to UTF-8 in JavaScript. */
    jsonBytesCross(json: Uint8Array): number
    jsonBytesDecode(json: Uint8Array): number
    columnarCross(
        json: string,
        text: Uint8Array,
        ends: Uint32Array,
        numbers: Float64Array,
    ): number
    columnarDecode(
        json: string,
        text: Uint8Array,
        ends: Uint32Array,
        numbers: Float64Array,
    ): number
    binaryCross(bytes: Uint8Array): number
    binaryDecode(bytes: Uint8Array): number
    msgpackCross(bytes: Uint8Array): number
    msgpackDecode(bytes: Uint8Array): number
    objectCross?(document: IrDocument): number
    objectDecode?(document: IrDocument): number
    verify(
        json: string,
        columnarJson: string,
        text: Uint8Array,
        ends: Uint32Array,
        numbers: Float64Array,
        binary: Uint8Array,
        msgpack: Uint8Array,
        object?: IrDocument,
    ): string | null | undefined
}

export interface Backend {
    id: BackendId
    binding: TransferBinding
    /** WASM linear memory in bytes (it grows and never shrinks). */
    memoryBytes(): number | undefined
}
