import { Packr } from 'msgpackr'

import type { IrDocument } from '../ir/Types/ir.types.ts'

// Plain MessagePack maps (no msgpackr record extension) that rmp-serde can
// read. `skipValues` drops undefined fields like JSON.stringify does; it is
// missing from msgpackr's typings, hence the untyped options object.
const options = { useRecords: false, skipValues: [undefined] }
const packr = new Packr(options)

/** Reference only: MessagePack via msgpackr (a runtime dependency). */
export function encodeMsgpack(document: IrDocument): Uint8Array {
    return packr.pack(document)
}
