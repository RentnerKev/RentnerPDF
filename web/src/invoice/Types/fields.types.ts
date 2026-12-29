import type { inputFields } from '../fields.ts'

/** An object in the input of an invoice, by what it describes. */
export type InputKind = keyof typeof inputFields
