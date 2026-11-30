import type { IrDocument } from '../ir/Types/ir.types.ts'
import { encodeBinary } from './binary.ts'
import { encodeColumnar } from './columnar.ts'
import { encodeJson } from './json.ts'
import { encodeMsgpack } from './msgpack.ts'
import type {
    Candidate,
    CandidateId,
    ColumnarPayload,
} from './Types/encoder.types.ts'

const utf8Length = (value: string): number => Buffer.byteLength(value, 'utf8')
const copy = (bytes: Uint8Array): Uint8Array => new Uint8Array(bytes)

const json: Candidate<string> = {
    id: 'json',
    label: 'a. JSON',
    reference: false,
    nativeOnly: false,
    encode: encodeJson,
    detach: (payload) => payload,
    bytes: utf8Length,
    cross: (binding, payload) => binding.jsonCross(payload),
    decode: (binding, payload) => binding.jsonDecode(payload),
}

const textEncoder = new TextEncoder()
let jsonBuffer = new Uint8Array(1 << 16)

/** Variant of a: the same JSON, UTF-8 encoded in JavaScript. */
function encodeJsonBytes(document: IrDocument): Uint8Array {
    const text = encodeJson(document)
    if (jsonBuffer.length < text.length * 3) {
        jsonBuffer = new Uint8Array(
            Math.max(text.length * 3, jsonBuffer.length * 2),
        )
    }
    const { written } = textEncoder.encodeInto(text, jsonBuffer)
    return jsonBuffer.subarray(0, written)
}

const jsonBytes: Candidate<Uint8Array> = {
    id: 'json-bytes',
    label: "a'. JSON as UTF-8 bytes",
    reference: false,
    nativeOnly: false,
    encode: encodeJsonBytes,
    detach: copy,
    bytes: (payload) => payload.byteLength,
    cross: (binding, payload) => binding.jsonBytesCross(payload),
    decode: (binding, payload) => binding.jsonBytesDecode(payload),
}

const columnar: Candidate<ColumnarPayload> = {
    id: 'columnar',
    label: 'b. JSON + columnar',
    reference: false,
    nativeOnly: false,
    encode: encodeColumnar,
    detach: (payload) => ({ ...payload, text: copy(payload.text) }),
    bytes: (payload) =>
        utf8Length(payload.json) +
        payload.text.byteLength +
        payload.ends.byteLength +
        payload.numbers.byteLength,
    cross: (binding, payload) =>
        binding.columnarCross(
            payload.json,
            payload.text,
            payload.ends,
            payload.numbers,
        ),
    decode: (binding, payload) =>
        binding.columnarDecode(
            payload.json,
            payload.text,
            payload.ends,
            payload.numbers,
        ),
}

const binary: Candidate<Uint8Array> = {
    id: 'binary',
    label: 'c. Binary IR',
    reference: false,
    nativeOnly: false,
    encode: encodeBinary,
    detach: copy,
    bytes: (payload) => payload.byteLength,
    cross: (binding, payload) => binding.binaryCross(payload),
    decode: (binding, payload) => binding.binaryDecode(payload),
}

const msgpack: Candidate<Uint8Array> = {
    id: 'msgpack',
    label: 'MessagePack (ref.)',
    reference: true,
    nativeOnly: false,
    encode: encodeMsgpack,
    detach: copy,
    bytes: (payload) => payload.byteLength,
    cross: (binding, payload) => binding.msgpackCross(payload),
    decode: (binding, payload) => binding.msgpackDecode(payload),
}

function objectExport<T>(fn: T | undefined): T {
    if (!fn) throw new Error('N-API object conversion is native-only')
    return fn
}

const object: Candidate<IrDocument> = {
    id: 'object',
    label: 'N-API objects (ref.)',
    reference: true,
    nativeOnly: true,
    encode: (document) => document,
    detach: (payload) => payload,
    bytes: () => 0,
    cross: (binding, payload) =>
        objectExport(binding.objectCross).call(binding, payload),
    decode: (binding, payload) =>
        objectExport(binding.objectDecode).call(binding, payload),
}

export const candidates: readonly Candidate[] = [
    json,
    jsonBytes,
    columnar,
    binary,
    msgpack,
    object,
]

export function candidateById(id: string): Candidate {
    const candidate = candidates.find((entry) => entry.id === id)
    if (!candidate) throw new Error(`Unknown candidate ${id}`)
    return candidate
}

export type { CandidateId }
