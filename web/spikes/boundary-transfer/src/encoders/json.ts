import type { IrDocument } from '../ir/Types/ir.types.ts'

/** Candidate a: the IR objects already use the wire keys. */
export function encodeJson(document: IrDocument): string {
    return JSON.stringify(document)
}
